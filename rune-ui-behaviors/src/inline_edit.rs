use std::fmt::Display;
use std::rc::Rc;

use rune::{Cx, El, KeyEvent, TextEdit, TextStyle, Tx, text_input};
use ui_behaviors::InlineEdit as Model;
use ui_behaviors::inline_edit::{
    EndReason, InputKey, Outcome, Start, StartReason, on_input_key, on_shown_key,
};

use crate::keys::{self, Keys};
use crate::lens::Lens;

/// Inline editing's state for the app to store: which value is being edited
/// ([`ui_behaviors::InlineEdit`]) and the input's editor. It changes through [`InlineEdit`], so
/// the model is read-only from here.
pub struct InlineEditState<K> {
    model: Model<K>,
    editor: TextEdit,
    /// How many edits started or saved, so that a host can tell whether one did since a moment.
    changes: u64,
}

impl<K: Clone + PartialEq> InlineEditState<K> {
    /// No value is being edited.
    pub fn new() -> Self {
        Self::default()
    }

    /// The model, read-only.
    pub fn model(&self) -> &Model<K> {
        &self.model
    }

    fn fill(&mut self) {
        let Some(opening) = self.model.opening() else {
            return;
        };
        let end = opening.text.len();
        self.editor = TextEdit::new(opening.text);
        let anchor = if opening.select_all { 0 } else { end };
        self.editor.set_selection(anchor, end);
    }
}

impl<K> Default for InlineEditState<K> {
    fn default() -> Self {
        InlineEditState {
            model: Model::default(),
            editor: TextEdit::default(),
            changes: 0,
        }
    }
}

type Read<S, K, T> = Rc<dyn Fn(&S, &K) -> T>;
type Commit<S, K> = Rc<dyn Fn(&mut S, &K, &str, EndReason, &mut Tx) -> bool>;
type Listener<S, K, R> = Rc<dyn Fn(&mut S, &K, R, &mut Tx)>;
type Decorate<S> = Rc<dyn Fn(&S, El) -> El>;
type Target<K> = Rc<dyn Fn(&K) -> String>;

/// Edits the app's values where they're shown, over the app's [`InlineEditState`] in its root
/// state `S`: a title, a name in a list, a cell. `K` is the app's key for a value. A cheap
/// descriptor. Build it where needed, in `view` and in a handler that starts or ends an edit.
///
/// The app draws each value in an element of its own and passes it through
/// [`InlineEdit::value`]. While [`InlineEdit::input`] gives a text field for a value, the app
/// draws that instead, or inside the element:
///
/// ```
/// use rune_ui_behaviors::rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, col, el, text};
/// use rune_ui_behaviors::{InlineEdit, InlineEditState, lens};
///
/// struct App {
///     names: Vec<String>,
///     edit: InlineEditState<usize>,
/// }
///
/// fn names() -> InlineEdit<App, usize> {
///     InlineEdit::new(
///         "name",
///         lens!(App => edit),
///         |s: &App, &i| s.names[i].clone(),
///         |s: &mut App, &i, text, _, _| {
///             if text.is_empty() {
///                 return false;
///             }
///             s.names[i] = text.to_owned();
///             true
///         },
///     )
///     .label(|_, i| format!("Name {}", i + 1))
/// }
///
/// fn view(s: &App, cx: &mut Cx<App>) -> El {
///     let names = names();
///     col().children((0..s.names.len()).map(|i| {
///         names.input(s, cx, &i).unwrap_or_else(|| {
///             let shown = el().role("listitem").child(text(s.names[i].clone()));
///             names.value(s, cx, &i, shown)
///         })
///     }))
/// }
///
/// let app = App { names: vec!["Ada".into()], edit: InlineEditState::new() };
/// let mut rt = Runtime::new(app, view, (320.0, 240.0), Env::default());
/// rt.frame(0.0);
/// // Tab to the name, start over with "I", type on and save.
/// for key in [Key::Tab, Key::Text("I".into()), Key::Text("da".into()), Key::Enter] {
///     rt.key(KeyEvent { key, mods: Mods::default() });
///     rt.frame(1.0 / 60.0);
/// }
/// assert_eq!(rt.state.names, ["Ida"]);
/// ```
///
/// On the shown value, Enter or F2 edits its text, selected, as a double click does. A
/// printable character starts over with it. Space, and every key with Control, Alt or Command,
/// stays the app's, as every key of a value that can't be edited does.
///
/// In the input, Enter and Tab save, as leaving it does, and Escape puts the text back. Those
/// keys go no further, so Escape doesn't close a popup around the value and Enter doesn't
/// press a dialog's default button. In a [`InlineEdit::multiline`] input Shift+Enter is a new
/// line. While an input method composes, every key is the input method's.
///
/// The app's commit may refuse the text. The input then stays with its text and focus. Focus
/// that left the input stays where it went, and the input waits for the user to come back.
/// Leaving the input asks the app again, also when its commit moved focus itself. Text that is
/// still the value ends editing without a commit.
///
/// A value removed while its input has focus is still asked to save, with its old key. End the
/// edit with [`EndReason::Cancelled`] before removing it, or refuse a key that is gone.
///
/// When editing ends, focus goes back to the element that had it when editing started. If that
/// one is gone, it goes to the value's element, whose key is [`InlineEdit::value_key`], and then
/// where Rune's own rescue puts it: the next Tab stop in the nearest element around the input,
/// else that element. Focus goes to the first element in the window with the key, so where
/// several share it, such as a Rename button in each row, name another with
/// [`InlineEdit::focus_return`]. Focus the app moves in its commit, or moves or returns in
/// [`InlineEdit::on_end`], stays there, as focus that left the input does. A press on blank
/// space moves focus nowhere, so it goes to the value's element too.
///
/// # What a screen reader hears
///
/// - The shown value is what the app says it is: its element keeps its role and its name, such
///   as a `listitem` named by the text in it. A value that can be edited adds a description,
///   "Press Enter to edit", and an action, "Edit", for readers that list an element's actions
///   and for touch, where there is no Enter. It isn't a `button`, since Space does nothing on
///   it. A value that can't be edited adds neither, and where Rune gives an element that takes
///   no focus no name, a reader reads the text in it.
/// - The input is a text field named by [`InlineEdit::label`], with the text as its value.
///   Focus moving to it, and back to the value with its new text, says that editing started
///   and ended, so nothing is announced.
/// - A refused save moves nothing, so a reader hears nothing. Say why in the commit, with
///   `tx.announce`.
///
/// # What it sets on the app's elements
///
/// [`InlineEdit::value`] sets the element's key, description and double-press handler, and makes
/// it focusable. It adds to the key handler, which hears a key first. [`InlineEdit::input`] adds
/// to the field's key and focus handlers, which the kit sets in [`InlineEdit::field`], and sets
/// everything else it names there. Do not pass the input through
/// [`Layer::field`](crate::Layer::field), whose key handler would replace it.
///
/// A button beside the input, such as Save or Cancel, needs `preserve_focus_on_press(true)`
/// where a press focuses buttons. Without it the press leaves the input, which saves before
/// the button hears it.
///
/// # A host that keeps focus itself
///
/// A grid keeps focus on itself and never on a cell, so it can't use [`InlineEdit::value`]. It
/// asks [`InlineEdit::on_shown_key`] about each key for the active cell, starts a double click
/// with [`InlineEdit::start`], and draws [`InlineEdit::input`] in the cell. It sends focus to
/// itself with [`InlineEdit::focus_return`], and moves on in [`InlineEdit::on_end`], whose
/// reason says which way an Enter or a Tab went. [`Grid::editing`](crate::Grid::editing) does all
/// of that for a [`Grid`](crate::Grid).
///
/// # Where this differs from vercel
///
/// Beyond the model's differences ([`ui_behaviors::inline_edit`]):
///
/// - Starting on another value while one is being edited leaves that one, which saves it, and
///   drops its text if the app refuses it. vercel drops the text at once, and ignores a key on
///   another value.
/// - A value can be edited or not by [`InlineEdit::editable`]. vercel keeps Enter and typed
///   characters from the app on a value that can't. Here they're the app's.
/// - After the element that started editing is gone, focus goes to the value's element before
///   the element around the input, which vercel goes to. They are one when the value's element
///   holds the input.
/// - A removed input saves, as leaving it does, when it had focus. vercel leaves that to the
///   browser, which fires no `focusout` for it.
/// - The window going to the back saves nothing, since the input keeps its focus there. A
///   browser's `focusout` fires then, so vercel's saves.
/// - After a press on blank space focus goes to the value's element. vercel leaves the page with
///   none.
/// - The description and the action for assistive technology are new. vercel leaves the shown
///   value's semantics to the app.
pub struct InlineEdit<S, K> {
    keys: Keys,
    lens: Lens<S, (), InlineEditState<K>>,
    value: Read<S, K, String>,
    commit: Commit<S, K>,
    editable: Read<S, K, bool>,
    label: Read<S, K, String>,
    focus_return: Option<Target<K>>,
    multiline: bool,
    style: TextStyle,
    field: Decorate<S>,
    action: Rc<str>,
    hint: Rc<str>,
    started: Vec<Listener<S, K, StartReason>>,
    ended: Vec<Listener<S, K, EndReason>>,
}

impl<S, K> Clone for InlineEdit<S, K> {
    fn clone(&self) -> Self {
        InlineEdit {
            keys: self.keys,
            lens: self.lens,
            value: self.value.clone(),
            commit: self.commit.clone(),
            editable: self.editable.clone(),
            label: self.label.clone(),
            focus_return: self.focus_return.clone(),
            multiline: self.multiline,
            style: self.style,
            field: self.field.clone(),
            action: self.action.clone(),
            hint: self.hint.clone(),
            started: self.started.clone(),
            ended: self.ended.clone(),
        }
    }
}

impl<S: 'static, K: Clone + PartialEq + Display + 'static> InlineEdit<S, K> {
    /// `scope` prefixes the keys of the input, `scope/input`, and of the values; unique in the
    /// window. `value` reads a value's text as it is now.
    ///
    /// `commit` saves the text in the input as the value of a key, and returns whether it did.
    /// `false` keeps editing, such as for text that isn't valid. It isn't called for text that
    /// is still the value. It must not start or end an edit: do that in [`InlineEdit::on_end`].
    pub fn new(
        scope: &'static str,
        lens: Lens<S, (), InlineEditState<K>>,
        value: impl Fn(&S, &K) -> String + 'static,
        commit: impl Fn(&mut S, &K, &str, EndReason, &mut Tx) -> bool + 'static,
    ) -> Self {
        InlineEdit {
            keys: Keys::new(scope),
            lens,
            value: Rc::new(value),
            commit: Rc::new(commit),
            editable: Rc::new(|_, _| true),
            label: Rc::new(|_, _| "Value".to_owned()),
            focus_return: None,
            multiline: false,
            style: TextStyle::new(14.0, 400.0),
            field: Rc::new(|_, field| field),
            action: "Edit".into(),
            hint: "Press Enter to edit".into(),
            started: Vec::new(),
            ended: Vec::new(),
        }
    }

    /// Whether a value can be edited. Default: every one.
    pub fn editable(mut self, editable: impl Fn(&S, &K) -> bool + 'static) -> Self {
        self.editable = Rc::new(editable);
        self
    }

    /// The name assistive technology reads for the input of a value, such as its column.
    /// Default: "Value".
    pub fn label(mut self, label: impl Fn(&S, &K) -> String + 'static) -> Self {
        self.label = Rc::new(label);
        self
    }

    /// What assistive technology reads on a shown value that can be edited: the name of the
    /// action that starts editing, and a description that says how. Default: "Edit" and "Press
    /// Enter to edit".
    pub fn words(mut self, action: impl Into<Rc<str>>, hint: impl Into<Rc<str>>) -> Self {
        self.action = action.into();
        self.hint = hint.into();
        self
    }

    /// Takes several lines in the input, where Shift+Enter is a new line and Enter saves.
    pub fn multiline(mut self) -> Self {
        self.multiline = true;
        self
    }

    /// The input's text style. Default: 14 points, regular.
    pub fn text_style(mut self, style: TextStyle) -> Self {
        self.style = style;
        self
    }

    /// The kit's input, which sizes and paints the text field it is handed. The adapter adds its
    /// key, name and editor afterwards, so the kit sets none of those. Key and focus handlers
    /// set here run before the adapter's, and a key they take isn't heard again.
    pub fn field(mut self, decorate: impl Fn(&S, El) -> El + 'static) -> Self {
        self.field = Rc::new(decorate);
        self
    }

    /// The key of the element focus goes to when editing a value ends, in place of where it
    /// started. Nothing else takes it, unless the app moves focus itself.
    pub fn focus_return(mut self, target: impl Fn(&K) -> String + 'static) -> Self {
        self.focus_return = Some(Rc::new(target));
        self
    }

    /// Called after a value started being edited. Every listener added is called, in the order
    /// added.
    pub fn on_start(
        mut self,
        listener: impl Fn(&mut S, &K, StartReason, &mut Tx) + 'static,
    ) -> Self {
        self.started.push(Rc::new(listener));
        self
    }

    /// Called after a value stopped being edited, in the handler of the key or press that ended
    /// it, and after a commit that saved it. [`EndReason::saves`] says whether the text stands.
    /// An edit may start from here, and focus moved here stays. Every listener added is called,
    /// in the order added.
    pub fn on_end(mut self, listener: impl Fn(&mut S, &K, EndReason, &mut Tx) + 'static) -> Self {
        self.ended.push(Rc::new(listener));
        self
    }

    /// The value being edited.
    pub fn editing<'s>(&self, s: &'s S) -> Option<&'s K> {
        (self.lens.read)(s).1.model.editing()
    }

    /// The key [`InlineEdit::value`] gives the element of a value.
    pub fn value_key(&self, key: &K) -> String {
        self.keys.part(&format!("value/{key}"))
    }

    /// `el`, which the app drew for the value of `key`, with what starts editing it. The type's
    /// doc says what is set on it. Name the element yourself, through its role and text or with
    /// a label.
    ///
    /// Draw it for a value that is being edited only with [`InlineEdit::input`] inside it.
    pub fn value(&self, s: &S, _cx: &Cx<S>, key: &K, el: El) -> El {
        let el = el.key(self.value_key(key));
        if !(self.editable)(s, key) {
            return el;
        }
        let el = el.focusable(true);
        if self.editing(s) == Some(key) {
            return el;
        }
        let (on_key, on_action, on_press) = (self.clone(), self.clone(), self.clone());
        let (key, action_key, press_key) = (key.clone(), key.clone(), key.clone());
        el.description(&*self.hint)
            .a11y_action(
                "inline-edit",
                &*self.action,
                move |s: &mut S, tx: &mut Tx| {
                    on_action.start(s, &action_key, Start::new(StartReason::EditKey), tx);
                },
            )
            .on_double_press(move |s: &mut S, tx: &mut Tx| {
                on_press.start(s, &press_key, Start::new(StartReason::DoubleClick), tx);
            })
            .chain_on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                on_key.on_shown_key(s, &key, ev, tx)
            })
    }

    /// The text field for the value of `key` while it's being edited, to draw in place of the
    /// value. `None` otherwise.
    pub fn input(&self, s: &S, _cx: &Cx<S>, key: &K) -> Option<El> {
        let (_, state) = (self.lens.read)(s);
        if state.model.editing() != Some(key) {
            return None;
        }
        let field = text_input(&state.editor, self.style);
        let field = match self.multiline {
            true => field,
            false => field.single_line(),
        };
        let lens = self.lens;
        let (on_key, on_leave, left) = (self.clone(), self.clone(), key.clone());
        Some(
            (self.field)(s, field)
                .key(self.input_key())
                .label((self.label)(s, key))
                .select_all_on_focus(false)
                .focus_return(self.return_key(key).unwrap_or_else(|| self.value_key(key)))
                .on_edit(move |s: &mut S| &mut (lens.split)(s).1.editor)
                .chain_on_input_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                    on_key.input_key_pressed(s, ev, tx)
                })
                .chain_on_focus_change(move |s: &mut S, focused, tx: &mut Tx| {
                    // Rune tells a removed field that it lost focus too. Another value may be
                    // the one being edited by then, or the app drew the input somewhere else,
                    // where it has focus.
                    let gone = !focused && !on_leave.input_focused(tx);
                    if gone && on_leave.editing(s) == Some(&left) {
                        on_leave.end(s, EndReason::FocusOut, tx);
                    }
                }),
        )
    }

    /// A key pressed on the shown value of `key`, for a host that draws it without
    /// [`InlineEdit::value`]. Returns whether it started editing, which takes the key.
    pub fn on_shown_key(&self, s: &mut S, key: &K, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if self.editing(s) == Some(key) || !(self.editable)(s, key) {
            return false;
        }
        keys::press(ev, tx)
            .and_then(|press| on_shown_key(&press))
            .is_some_and(|start| self.start(s, key, start, tx))
    }

    /// Starts editing the value of `key` and focuses its input, and returns whether it did, for
    /// the app's own code such as a Rename button. [`Start::new`] starts with the value's text.
    ///
    /// Does nothing for a value that can't be edited or that is being edited already. Another
    /// value being edited ends first: its text is saved, and dropped if the app refuses it.
    pub fn start(&self, s: &mut S, key: &K, start: Start, tx: &mut Tx) -> bool {
        if self.editing(s) == Some(key) || !(self.editable)(s, key) {
            return false;
        }
        if self.editing(s).is_some() {
            // An input without focus was left already, and the app refused its text then.
            if self.input_focused(tx) {
                self.end(s, EndReason::FocusOut, tx);
            }
            self.end(s, EndReason::Replaced, tx);
        }
        let value = (self.value)(s, key);
        let origin = self.return_key(key).unwrap_or_else(|| {
            let focused = tx.focused().filter(|_| !self.input_focused(tx));
            focused.map_or_else(|| self.value_key(key), str::to_owned)
        });
        let reason = start.reason;
        let state = self.state(s);
        if !state.model.start(key.clone(), &value, start, Some(origin)) {
            return false;
        }
        state.changes = state.changes.wrapping_add(1);
        state.fill();
        tx.focus(self.input_key(), tx.by_keys());
        for listener in &self.started {
            listener(s, key, reason, tx);
        }
        true
    }

    /// Ends editing from the app's own code, and returns whether it ended:
    /// [`EndReason::Programmatic`] saves, with the text an input method is still composing, and
    /// [`EndReason::Cancelled`] puts the text back. The app may refuse the save, which leaves
    /// focus in the input.
    pub fn end(&self, s: &mut S, reason: EndReason, tx: &mut Tx) -> bool {
        let state = self.state(s);
        if reason.saves() {
            state.editor.finish_composition();
        }
        let mut outcome = state.model.end(&state.editor.text, reason);
        if let Outcome::Save { key, text, reason } = outcome {
            let saved = (self.commit)(s, &key, &text, reason, tx);
            let state = self.state(s);
            if saved {
                state.changes = state.changes.wrapping_add(1);
            }
            outcome = state.model.answer(saved);
        }
        match outcome {
            Outcome::Ended { key, reason, focus } => {
                // First, so that focus a listener moves or returns elsewhere wins.
                if let Some(origin) = focus.filter(|_| self.input_focused(tx)) {
                    tx.return_focus(origin, tx.by_keys());
                }
                for listener in &self.ended {
                    listener(s, &key, reason, tx);
                }
                true
            }
            Outcome::Refused { refocus } => {
                if refocus && !self.input_focused(tx) {
                    tx.return_focus(self.input_key(), tx.by_keys());
                }
                false
            }
            Outcome::Nothing | Outcome::Save { .. } => false,
        }
    }

    fn input_key_pressed(&self, s: &mut S, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if self.state(s).editor.is_composing() {
            return false;
        }
        let Some(press) = keys::press(ev, tx) else {
            return false;
        };
        match on_input_key(&press, self.multiline) {
            InputKey::End(reason) => {
                self.end(s, reason, tx);
                true
            }
            InputKey::Consume => true,
            InputKey::Pass => false,
        }
    }

    /// Whether the editor's own rule lets the value of `key` be edited.
    pub(crate) fn can_edit(&self, s: &S, key: &K) -> bool {
        (self.editable)(s, key)
    }

    /// The same editor, refusing a save without asking the app's commit where `allows` says no.
    pub(crate) fn refusing_unless(mut self, allows: impl Fn(&S, &K) -> bool + 'static) -> Self {
        let commit = self.commit.clone();
        self.commit = Rc::new(move |s, key, text, reason, tx| {
            allows(s, key) && commit(s, key, text, reason, tx)
        });
        self
    }

    /// A count that grows whenever an edit starts or saves.
    pub(crate) fn changes(&self, s: &S) -> u64 {
        (self.lens.read)(s).1.changes
    }

    fn state<'s>(&self, s: &'s mut S) -> &'s mut InlineEditState<K> {
        (self.lens.split)(s).1
    }

    fn input_key(&self) -> String {
        self.keys.part("input")
    }

    fn input_focused(&self, tx: &Tx) -> bool {
        tx.focused() == Some(self.input_key().as_str())
    }

    fn return_key(&self, key: &K) -> Option<String> {
        self.focus_return.as_ref().map(|target| target(key))
    }
}
