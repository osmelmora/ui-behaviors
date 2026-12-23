use std::rc::Rc;

use rune::{
    Autofill, ClipboardContent, Color, Cx, El, InputMode, InputPress, Key, KeyEvent, TextEdit,
    TextStyle, Tx, col, row, text_input,
};
use ui_behaviors::LayoutDirection;
use ui_behaviors::otp::{Edit, EditKind, Otp};

use crate::keys::{self, Keys};
use crate::lens::Lens;

/// The invisible field's text: vercel's 16 points, which keeps a phone from zooming in on it.
const FIELD_TEXT: TextStyle = TextStyle::new(16.0, 400.0);

/// A one-time code input's state for the app to store: the [`ui_behaviors::Otp`] and the
/// field's editor. Change the code with [`OtpInput::set_value`], which also writes the field,
/// so the model is read-only from here.
pub struct OtpInputState {
    model: Otp,
    editor: TextEdit,
    /// The slot a press selected as it focused the field, which the focus keeps.
    pressed: Option<usize>,
    /// How many steps the editor's redo held after the last edit. More now means an undo.
    redo: usize,
}

impl OtpInputState {
    /// Wraps `model`, its code in the field.
    pub fn new(model: Otp) -> Self {
        let editor = TextEdit::new(model.value());
        OtpInputState {
            model,
            editor,
            pressed: None,
            redo: 0,
        }
    }

    /// The model, read-only. Change the code with [`OtpInput::set_value`].
    pub fn model(&self) -> &Otp {
        &self.model
    }

    fn select(&mut self, (start, end): (usize, usize)) {
        let text = &self.editor.text;
        let (anchor, focus) = (byte_at(text, start), byte_at(text, end));
        if (self.editor.anchor, self.editor.focus) != (anchor, focus) {
            self.editor.set_selection(anchor, focus);
        }
    }

    fn selection(&self) -> (usize, usize) {
        let text = &self.editor.text;
        (
            chars_before(text, self.editor.anchor),
            chars_before(text, self.editor.focus),
        )
    }
}

/// One slot as the kit draws it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct OtpSlotView {
    /// The slot's place, 0 for the first.
    pub index: usize,
    /// The character in the slot, `None` when it's empty.
    pub char: Option<char>,
    /// Typing goes here: the selected character, or the empty slot after the code, while the
    /// field has focus.
    pub active: bool,
    /// The slot draws a caret: it's active and empty. The field's own caret is hidden.
    pub fake_caret: bool,
    /// The code is disabled.
    pub disabled: bool,
}

type RenderSlot<S> = Rc<dyn Fn(&S, &OtpSlotView) -> El>;
type Decorate<S> = Rc<dyn Fn(&S, El) -> El>;
type Callback<S> = Rc<dyn Fn(&mut S, &str, &mut Tx)>;

/// A one-time code input over the app's [`OtpInputState`] in its root state `S`, by vercel's
/// OTP input. A cheap descriptor. Build it where needed, in `view` and in a handler that sets
/// the code.
///
/// One invisible text field holds the code and lies over the slots: a `textbox` with its name,
/// whose value is the code. It is the one Tab stop. The slots are drawn from the code and the
/// field's selection and are hidden from assistive technology, so a screen reader hears one
/// field. The field asks for a one-time code from autofill, and for a numeric keyboard when
/// the code takes digits.
///
/// `ui-behaviors` reads every edit whole, so typing, an input method's commit, autofill and a
/// paste all go through it. Characters the charset doesn't take are refused, full-width forms
/// become ASCII, spaces and dashes in a paste go, and a whole code replaces the code. A write
/// that replaces the whole text, such as an assistive technology setting the value or Rune's
/// web autofill, is read whole, as the editor's newest undo step shows it. A typed character
/// the charset doesn't take is refused before the editor records it, so redo survives it. A
/// paste is one step the editor's undo takes back, and an undo keeps the caret it puts back.
/// The field has no `max_len`: Rune would cut an input method's commit before the model saw it
/// whole. While an input method composes, the code and its keys are the input method's.
///
/// The slot under the caret is selected, so typing replaces it, and a deletion keeps the caret
/// where the character was. Left, Right, Home and End without modifiers move a slot at a time,
/// with the arrows swapped right to left. A press selects the slot under it, or the empty slot
/// after the code, focusing the field without the ring.
///
/// [`OtpInput::on_change`] hears every change a user makes, and [`OtpInput::on_complete`] each
/// one that fills every slot with a code unlike the one before.
///
/// Where this differs from vercel, beyond the model's differences ([`ui_behaviors::otp`]):
/// vercel leaves a touch press to the browser, for a phone's paste menu, and selects the slot
/// on its click. Here every press selects its slot at once.
///
/// A limitation: a tap on the focused field after the touch keyboard was dismissed doesn't
/// bring the keyboard back. Rune reopens it only for a press the field leaves to the editor,
/// and the editor places the caret by the invisible field's glyphs, which don't lie under the
/// slots, so the slot snapped to from there isn't the one tapped. The field keeps the press,
/// which selects the slot tapped.
pub struct OtpInput<S> {
    wiring: Wiring<S>,
    name: String,
    field: Decorate<S>,
    slot: RenderSlot<S>,
    slots: Decorate<S>,
}

struct Wiring<S> {
    keys: Keys,
    lens: Lens<S, (), OtpInputState>,
    change: Option<Callback<S>>,
    complete: Option<Callback<S>>,
}

impl<S> Clone for Wiring<S> {
    fn clone(&self) -> Self {
        Wiring {
            keys: self.keys,
            lens: self.lens,
            change: self.change.clone(),
            complete: self.complete.clone(),
        }
    }
}

impl<S: 'static> OtpInput<S> {
    /// `scope` keys the field and prefixes the slots' keys, `scope/slot/0` and on; unique in
    /// the window.
    pub fn new(scope: &'static str, lens: Lens<S, (), OtpInputState>) -> Self {
        OtpInput {
            wiring: Wiring {
                keys: Keys::new(scope),
                lens,
                change: None,
                complete: None,
            },
            name: "Verification code".to_owned(),
            field: Rc::new(|_, field| field),
            slot: Rc::new(|_, _| rune::el()),
            slots: Rc::new(|_, slots| slots),
        }
    }

    /// The kit's look of one slot: its box, its character and its caret. The adapter keys it
    /// and hides it from assistive technology.
    pub fn slot(mut self, render: impl Fn(&S, &OtpSlotView) -> El + 'static) -> Self {
        self.slot = Rc::new(render);
        self
    }

    /// The kit's row of slots, which lays out the slots it is handed, such as with a gap.
    pub fn slots(mut self, decorate: impl Fn(&S, El) -> El + 'static) -> Self {
        self.slots = Rc::new(decorate);
        self
    }

    /// The app's words and states for the invisible text field, such as a
    /// [`Field::control`](crate::Field::control). The adapter builds that input and adds its key,
    /// name, look, states and handlers afterwards. Return the input you were given, and leave what
    /// it accepts, such as its length, to `OtpInput`: a limit there cuts a code short before
    /// `OtpInput` reads it.
    pub fn field(mut self, decorate: impl Fn(&S, El) -> El + 'static) -> Self {
        self.field = Rc::new(decorate);
        self
    }

    /// The name assistive technology reads for the field. Default: "Verification code".
    pub fn label(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    /// Called with the code after every change a user makes. Not called for
    /// [`OtpInput::set_value`].
    pub fn on_change(mut self, callback: impl Fn(&mut S, &str, &mut Tx) + 'static) -> Self {
        self.wiring.change = Some(Rc::new(callback));
        self
    }

    /// Called with the code when a change a user makes fills every slot with a code unlike
    /// the one before, after that change's [`OtpInput::on_change`].
    pub fn on_complete(mut self, callback: impl Fn(&mut S, &str, &mut Tx) + 'static) -> Self {
        self.wiring.complete = Some(Rc::new(callback));
        self
    }

    /// The slots with the field over them, laid out in `dir`.
    pub fn view(&self, s: &S, cx: &Cx<S>, dir: LayoutDirection) -> El {
        let wiring = &self.wiring;
        let keys = wiring.keys;
        let lens = wiring.lens;
        let (_, state) = (lens.read)(s);
        let model = &state.model;
        let disabled = model.disabled();
        let slots: Vec<El> = (model.slots().into_iter().enumerate())
            .map(|(index, slot)| {
                let view = OtpSlotView {
                    index,
                    char: slot.char,
                    active: slot.active,
                    fake_caret: slot.fake_caret,
                    disabled,
                };
                (self.slot)(s, &view).key(slot_key(keys, index))
            })
            .collect();
        let count = slots.len();
        let edges = slot_edges(cx, keys, count);
        let mode = match model.charset().numeric() {
            true => InputMode::Numeric,
            false => InputMode::Text,
        };
        let (edit, caret, key, paste, press, focus) = (
            wiring.clone(),
            wiring.clone(),
            wiring.clone(),
            wiring.clone(),
            wiring.clone(),
            wiring.clone(),
        );
        let field = (self.field)(s, text_input(&state.editor, FIELD_TEXT).single_line())
            .key(keys.owner())
            .label(self.name.clone())
            .color(Color::TRANSPARENT)
            .caret(Color::TRANSPARENT, Color::TRANSPARENT)
            .input_mode(mode)
            .autofill(Autofill::OneTimeCode)
            .disabled(disabled)
            .read_only(model.read_only())
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .on_edit(move |s: &mut S| &mut (lens.split)(s).1.editor)
            .on_input_change(move |s: &mut S, tx: &mut Tx| edit.edited(s, tx))
            .on_input_selection(move |s: &mut S, _: &mut Tx| caret.caret_moved(s))
            .on_input_key(keys::shows_ring(
                move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| key.key(s, ev, dir, tx),
            ))
            .on_input_paste(move |s: &mut S, content: &ClipboardContent, tx: &mut Tx| {
                paste.paste(s, content.text(), tx)
            })
            .on_input_press(move |s: &mut S, at: &InputPress, tx: &mut Tx| {
                press.press(s, slot_at(&edges, count, at, dir), tx)
            })
            .on_focus_change(move |s: &mut S, focused, _: &mut Tx| focus.focus(s, focused));
        let row = (self.slots)(s, row().key(keys.part("slots")).children(slots));
        col()
            .dir(keys::rune_dir(dir))
            .child(row.a11y_hidden())
            .child(field)
    }

    /// The app sets the code, kept to the characters the charset takes and cut to the length.
    /// It goes into the field with the caret after it, and calls back nothing.
    pub fn set_value(&self, s: &mut S, value: &str) {
        let state = self.wiring.state(s);
        state.model.set_value(value);
        state.editor.replace_text(state.model.value());
        state.redo = state.editor.history_len().1;
        let selection = state.model.selection();
        state.select(selection);
    }

    /// Disables or enables the field: disabled, it takes no focus and the code doesn't change.
    pub fn set_disabled(&self, s: &mut S, disabled: bool) {
        self.wiring.state(s).model.set_disabled(disabled);
    }

    /// Makes the field read-only, or editable again: read-only, it takes focus and the arrows,
    /// and the code doesn't change.
    pub fn set_read_only(&self, s: &mut S, read_only: bool) {
        self.wiring.state(s).model.set_read_only(read_only);
    }
}

impl<S: 'static> Wiring<S> {
    fn state<'s>(&self, s: &'s mut S) -> &'s mut OtpInputState {
        (self.lens.split)(s).1
    }

    fn edited(&self, s: &mut S, tx: &mut Tx) {
        let state = self.state(s);
        let text = state.editor.text.clone();
        let redo = state.editor.history_len().1;
        let kind = if state.editor.is_composing() {
            EditKind::Composing
        } else if redo > state.redo {
            EditKind::Undo
        } else if replaced_whole(&state.editor, state.model.value()) {
            EditKind::Whole
        } else {
            EditKind::Input
        };
        state.redo = redo;
        let edit = state.model.edited(&text, state.selection(), kind);
        if edit.rewrite {
            state.editor.amend_text(state.model.value());
        }
        self.carry(s, edit, tx);
    }

    fn caret_moved(&self, s: &mut S) {
        let state = self.state(s);
        if state.editor.is_composing() {
            return;
        }
        if let Some(selection) = state.model.selection_moved(state.selection()) {
            state.select(selection);
        }
    }

    fn key(&self, s: &mut S, ev: &KeyEvent, dir: LayoutDirection, tx: &mut Tx) -> bool {
        let state = self.state(s);
        if state.editor.is_composing() {
            return false;
        }
        if refused_text(ev, &state.model) {
            return true;
        }
        let Some(press) = keys::press(ev, tx) else {
            return false;
        };
        let Some(selection) = state.model.on_key(&press, dir) else {
            return false;
        };
        state.select(selection);
        true
    }

    /// Takes every paste, so the editor never pastes past the model.
    fn paste(&self, s: &mut S, text: &str, tx: &mut Tx) -> bool {
        let state = self.state(s);
        let edit = state.model.pasted(text);
        if edit.rewrite {
            state.editor.replace_text_recorded(state.model.value());
            state.redo = state.editor.history_len().1;
        }
        self.carry(s, edit, tx);
        true
    }

    fn press(&self, s: &mut S, index: usize, tx: &mut Tx) -> bool {
        let owner = self.keys.owner();
        let state = self.state(s);
        let Some(selection) = state.model.pressed(index) else {
            return false;
        };
        state.select(selection);
        if tx.focused() != Some(owner) {
            state.pressed = Some(index);
            tx.focus(owner, false);
        }
        true
    }

    fn focus(&self, s: &mut S, focused: bool) {
        let state = self.state(s);
        let pressed = state.pressed.take();
        if !focused {
            state.model.blur();
            return;
        }
        let mut selection = state.model.focus();
        if let Some(index) = pressed {
            selection = state.model.pressed(index).unwrap_or(selection);
        }
        state.select(selection);
    }

    fn carry(&self, s: &mut S, edit: Edit, tx: &mut Tx) {
        let state = self.state(s);
        if let Some(selection) = edit.select {
            state.select(selection);
        }
        let code = state.model.value().to_owned();
        if let (Some(callback), true) = (&self.change, edit.changed) {
            callback(s, &code, tx);
        }
        if let (Some(callback), true) = (&self.complete, edit.completed) {
            callback(s, &code, tx);
        }
    }
}

/// Whether the editor's newest step replaced the whole of `old`, as an assistive technology
/// setting the value and Rune's web autofill do: the selection before it held all of `old`.
/// Rune doesn't say what made an edit, so the step it records says.
fn replaced_whole(editor: &TextEdit, old: &str) -> bool {
    let Some(history) = editor.history_json(1, 0) else {
        return false;
    };
    let step = &history["undo"][0];
    let at = |side: &str| {
        step["b"][side]
            .as_u64()
            .and_then(|at| usize::try_from(at).ok())
    };
    let (anchor, focus) = (at("a"), at("f"));
    step["bl"].as_u64() == u64::try_from(old.len()).ok()
        && (anchor.min(focus), anchor.max(focus)) == (Some(0), Some(old.len()))
        && step["al"].as_u64() == u64::try_from(editor.text.len()).ok()
}

/// Whether `ev` types one character the code doesn't take, which the field refuses before the
/// editor records it: a refused edit the editor recorded would end its redo. An input method's
/// commit isn't a key and goes through the edit.
fn refused_text(ev: &KeyEvent, model: &Otp) -> bool {
    let Key::Text(typed) = &ev.key else {
        return false;
    };
    let mut chars = typed.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else {
        return false;
    };
    let mods = ev.mods;
    let shortcut = mods.cmd || mods.ctrl || mods.alt || mods.logo;
    !shortcut && !c.is_control() && !model.takes(c)
}

fn slot_key(keys: Keys, index: usize) -> String {
    keys.part(&format!("slot/{index}"))
}

/// Each slot's left and right edge, in points from the field's left edge, as layout last put
/// them. Empty before the first layout.
fn slot_edges<S>(cx: &Cx<S>, keys: Keys, count: usize) -> Vec<(f32, f32)> {
    // Read every key before checking any: Rune gives a view rects only for keys it read, and
    // each settle pass adds only the new reads, so stopping at the first missing rect left the
    // later slots missing after the first commit.
    let field = cx.layout(keys.owner());
    let slots: Vec<_> = (0..count)
        .map(|index| cx.layout(&slot_key(keys, index)))
        .collect();
    let Some([left, ..]) = field else {
        return Vec::new();
    };
    slots
        .into_iter()
        .map(|rect| rect.map(|[x, _, w, _]| (x - left, x + w - left)))
        .collect::<Option<_>>()
        .unwrap_or_default()
}

/// The slot under a press: the one it lands in, else the nearest. Before the first layout, the
/// field's width shared evenly, from the start edge `dir` gives.
fn slot_at(edges: &[(f32, f32)], count: usize, press: &InputPress, dir: LayoutDirection) -> usize {
    let at = press.pointer();
    let last = count.saturating_sub(1);
    if edges.len() != count {
        let share = match at.w > 0.0 {
            true => (at.x / at.w * count as f32).floor().max(0.0) as usize,
            false => 0,
        };
        let index = share.min(last);
        return match dir {
            LayoutDirection::LeftToRight => index,
            LayoutDirection::RightToLeft => last - index,
        };
    }
    let off = |&(left, right): &(f32, f32)| (left - at.x).max(at.x - right).max(0.0);
    (0..count)
        .min_by(|&a, &b| off(&edges[a]).total_cmp(&off(&edges[b])))
        .unwrap_or(0)
}

/// The byte offset of the `chars`th character of `text`, or its end.
fn byte_at(text: &str, chars: usize) -> usize {
    text.char_indices()
        .nth(chars)
        .map_or(text.len(), |(i, _)| i)
}

/// How many characters of `text` start before byte `byte`.
fn chars_before(text: &str, byte: usize) -> usize {
    text.char_indices().take_while(|&(i, _)| i < byte).count()
}
