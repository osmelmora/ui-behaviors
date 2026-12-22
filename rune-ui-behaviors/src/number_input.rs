use std::rc::Rc;
use std::time::Duration;

use rune::a11y::Action;
use rune::{Cx, Drag, El, KeyEvent, Phase, TextEdit, TextStyle, Tx, el, text, text_input};
use ui_behaviors::number_input::{NotANumber, Outcome, Stepper};
use ui_behaviors::{DragEnd, NumberInput as Model};

use crate::keys::{self, Keys};
use crate::lens::Lens;

const REPEAT_AFTER: Duration = Duration::from_millis(400);
const REPEAT_EVERY: Duration = Duration::from_millis(60);

/// A number input's state for the app to store: the [`ui_behaviors::NumberInput`] and the
/// field's editor. Change the value with [`NumberInput::set_value`], which also writes the
/// field, so the model is read-only from here.
pub struct NumberInputState {
    model: Model,
    editor: TextEdit,
    caret: (usize, usize),
}

impl NumberInputState {
    /// Wraps `model`, its text in the field with the caret at the end.
    pub fn new(model: Model) -> Self {
        let editor = TextEdit::new(model.text());
        let caret = (editor.anchor, editor.focus);
        NumberInputState {
            model,
            editor,
            caret,
        }
    }

    /// The model, read-only. Change the value with [`NumberInput::set_value`].
    pub fn model(&self) -> &Model {
        &self.model
    }

    fn write_text(&mut self) {
        if self.editor.text != self.model.text() {
            self.editor.replace_text(self.model.text());
            self.caret = (self.editor.anchor, self.editor.focus);
        }
    }
}

/// The number input's parts, each already wired, for the kit to lay out. A stepper the kit
/// leaves out is not mounted. A stepper is an unkeyed element that hears the press, around the
/// button with the kit's look, and is as large as that look. So the look sets its own size.
#[non_exhaustive]
pub struct NumberInputParts {
    /// The text field, the `spinbutton` itself, already keyed, named and wired.
    pub field: El,
    /// The button that steps up.
    pub increment: El,
    /// The button that steps down.
    pub decrement: El,
}

type Decorate<S> = Rc<dyn Fn(&S, El) -> El>;
type RenderStepper<S> = Rc<dyn Fn(&S, bool) -> El>;
type Callback<S> = Rc<dyn Fn(&mut S, f64, &mut Tx)>;

/// A number input over the app's [`NumberInputState`] in its root state `S`. A cheap
/// descriptor. Build it where needed, in `view` and in a handler that sets the value.
///
/// The field is the WAI-ARIA `spinbutton`: it reads its name, its text as the value, the
/// value, [`Grid::min`](ui_behaviors::number::Grid::min) and
/// [`Grid::end`](ui_behaviors::number::Grid::end) as its range with the grid's step, and
/// `invalid` while its text doesn't read as a number in that range. It is the one Tab stop.
/// `ui-behaviors` owns its keys through the field's key handler: Up and Down step, Shift with
/// them and the Page keys take the large step, Home and End go to the ends, Enter commits the
/// text and goes on to the editor, and Escape puts back what an uncommitted edit or step
/// changed. Left, Right and every other key stay with the editor, and keys pass to the
/// editor untouched while an input method composes. Rune's step handler carries only
/// assistive technology's Increment and Decrement.
///
/// Escape with nothing to put back reaches the editor, which blurs the field, or, in a modal,
/// Rune's dismissal of it. Do not pass the field through
/// [`Layer::field`](crate::Layer::field), whose key handler would replace the widget's.
///
/// The two steppers are buttons that control the field and take no focus. A press on one
/// steps once, and holding it repeats after 400 ms every 60 ms while the pointer stays on it,
/// up to the end it steps toward. Shift with the press takes the large step. The press puts
/// focus in the field without the ring, and leaves a focused field focused. Escape while a
/// stepper is held, a window blur and a modal opening cancel the press. A cancelled press puts
/// back the value and the text from just before it and commits nothing, and a typed edit from
/// before it stays uncommitted. Focus leaving the field during a press commits the text when
/// the press ends. A stepper at its end reads as disabled. Assistive technology's Click on a
/// stepper steps once.
///
/// [`NumberInput::on_change`] hears every change live: typed text that reads as a number in
/// range, each step, and Escape putting a value back. [`NumberInput::on_commit`] hears a
/// value that stands and differs from where its interaction started: when focus leaves the
/// field or Enter commits the text, when a key comes up after key steps, when a stepper press
/// is released, and at once for assistive technology's steps and set values.
pub struct NumberInput<S> {
    wiring: Wiring<S>,
    style: TextStyle,
    field: Decorate<S>,
    increment: (String, RenderStepper<S>),
    decrement: (String, RenderStepper<S>),
}

struct Wiring<S> {
    keys: Keys,
    lens: Lens<S, (), NumberInputState>,
    change: Option<Callback<S>>,
    commit: Option<Callback<S>>,
}

impl<S> Clone for Wiring<S> {
    fn clone(&self) -> Self {
        Wiring {
            keys: self.keys,
            lens: self.lens,
            change: self.change.clone(),
            commit: self.commit.clone(),
        }
    }
}

impl<S: 'static> NumberInput<S> {
    /// `scope` keys the field and prefixes the steppers' keys; unique in the window.
    pub fn new(scope: &'static str, lens: Lens<S, (), NumberInputState>) -> Self {
        NumberInput {
            wiring: Wiring {
                keys: Keys::new(scope),
                lens,
                change: None,
                commit: None,
            },
            style: TextStyle::new(14.0, 400.0),
            field: Rc::new(|_, field| field),
            increment: ("Increment".to_owned(), Rc::new(|_, _| text("+"))),
            decrement: ("Decrement".to_owned(), Rc::new(|_, _| text("−"))),
        }
    }

    /// The kit's field, which sizes and paints the text input it is handed. The adapter builds
    /// that input and adds its key, name, states and handlers afterwards, so the kit sets
    /// none of those.
    pub fn field(mut self, decorate: impl Fn(&S, El) -> El + 'static) -> Self {
        self.field = Rc::new(decorate);
        self
    }

    /// The field's text style. Default: 14 points, regular.
    pub fn text_style(mut self, style: TextStyle) -> Self {
        self.style = style;
        self
    }

    /// The name assistive technology reads for [`NumberInputParts::increment`] ("Increase
    /// quantity"), and the kit's look for it, given whether it is disabled. Default:
    /// "Increment" and a plus sign.
    pub fn increment(
        mut self,
        name: impl Into<String>,
        render: impl Fn(&S, bool) -> El + 'static,
    ) -> Self {
        self.increment = (name.into(), Rc::new(render));
        self
    }

    /// The name and look of [`NumberInputParts::decrement`], as [`NumberInput::increment`]
    /// takes them. Default: "Decrement" and a minus sign.
    pub fn decrement(
        mut self,
        name: impl Into<String>,
        render: impl Fn(&S, bool) -> El + 'static,
    ) -> Self {
        self.decrement = (name.into(), Rc::new(render));
        self
    }

    /// Called with the value after every change a user makes, live. Not called for
    /// [`NumberInput::set_value`].
    pub fn on_change(mut self, callback: impl Fn(&mut S, f64, &mut Tx) + 'static) -> Self {
        self.wiring.change = Some(Rc::new(callback));
        self
    }

    /// Called with the value when a value a user changed stands, after that change's
    /// [`NumberInput::on_change`].
    pub fn on_commit(mut self, callback: impl Fn(&mut S, f64, &mut Tx) + 'static) -> Self {
        self.wiring.commit = Some(Rc::new(callback));
        self
    }

    /// The number input named `name`, as parts to lay out.
    pub fn view(&self, s: &S, _cx: &Cx<S>, name: &str) -> NumberInputParts {
        let wiring = &self.wiring;
        let keys = wiring.keys;
        let (_, state) = (wiring.lens.read)(s);
        let model = &state.model;
        let grid = model.grid();
        let lens = wiring.lens;
        let (edit, caret, key, key_up) = (
            wiring.clone(),
            wiring.clone(),
            wiring.clone(),
            wiring.clone(),
        );
        let (blur, step, set) = (wiring.clone(), wiring.clone(), wiring.clone());
        let field = (self.field)(s, text_input(&state.editor, self.style).single_line())
            .key(keys.owner())
            .role("spinbutton")
            .label(name)
            .range_value(model.value(), grid.min(), grid.end())
            .range_step(grid.step())
            .invalid(model.invalid())
            .disabled(model.disabled())
            .on_edit(move |s: &mut S| &mut (lens.split)(s).1.editor)
            .on_input_change(move |s: &mut S, tx: &mut Tx| edit.edited(s, tx))
            .on_input_selection(move |s: &mut S, _: &mut Tx| caret.caret_moved(s))
            .on_input_key(keys::shows_ring(
                move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| key.key(s, ev, tx),
            ))
            .on_key_up(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| key_up.key_up(s, ev, tx))
            .on_focus_change(move |s: &mut S, focused, tx: &mut Tx| {
                if !focused {
                    blur.blur(s, tx);
                }
            })
            .on_step(move |s: &mut S, delta, tx: &mut Tx| step.assistive_step(s, delta, tx))
            .on_set_value(move |s: &mut S, value, tx: &mut Tx| set.assistive_set(s, value, tx));
        NumberInputParts {
            field,
            increment: self.stepper(s, model, Stepper::Increment),
            decrement: self.stepper(s, model, Stepper::Decrement),
        }
    }

    /// The app sets the value, which snaps to the grid and goes into the field. It drops typed
    /// text and an uncommitted interaction, ends a held stepper's press, and calls back nothing.
    /// NaN changes nothing.
    pub fn set_value(&self, s: &mut S, value: f64) -> Result<(), NotANumber> {
        let (_, state) = (self.wiring.lens.split)(s);
        state.model.set_value(value)?;
        state.write_text();
        Ok(())
    }

    /// Disables or enables the field and both steppers. Disabling commits typed text, as
    /// focus leaving the field does, through [`NumberInput::on_commit`], and ends a held
    /// stepper's press.
    pub fn set_disabled(&self, s: &mut S, disabled: bool, tx: &mut Tx) {
        let out = (self.wiring.lens.split)(s).1.model.set_disabled(disabled);
        self.wiring.carry(s, out, tx);
    }

    fn stepper(&self, s: &S, model: &Model, which: Stepper) -> El {
        let keys = self.wiring.keys;
        let ((name, render), part) = match which {
            Stepper::Increment => (&self.increment, "increment"),
            Stepper::Decrement => (&self.decrement, "decrement"),
        };
        let disabled = !model.can_step(which);
        let (hold, click) = (self.wiring.clone(), self.wiring.clone());
        let button = render(s, disabled)
            .key(keys.part(part))
            .role("button")
            .label(name.clone())
            .controls(keys.owner())
            .focusable(false)
            .disabled(disabled)
            .group_press()
            .a11y_actions(&[Action::Click]);
        // Rune cancels the drag of an element that turns disabled, as a held stepper does at its
        // end, so the press belongs to an element around the button that never does.
        el().focusable(false)
            .preserve_focus_on_press(true)
            .press_group()
            .on_drag(move |s: &mut S, d: &mut Drag, tx: &mut Tx| hold.hold(s, which, d, tx))
            .on_a11y_action(move |s: &mut S, _, action, tx: &mut Tx| {
                let clicks = action == Action::Click;
                if clicks {
                    click.click(s, which, tx);
                }
                clicks
            })
            .child(button)
    }
}

impl<S: 'static> Wiring<S> {
    fn state<'s>(&self, s: &'s mut S) -> &'s mut NumberInputState {
        (self.lens.split)(s).1
    }

    fn edited(&self, s: &mut S, tx: &mut Tx) {
        let state = self.state(s);
        let out = state.model.on_text(&state.editor.text);
        if state.editor.text != state.model.text() {
            state.editor.replace_text(state.model.text());
            let (anchor, focus) = state.caret;
            state.editor.set_selection(anchor, focus);
        }
        self.carry(s, out, tx);
    }

    fn caret_moved(&self, s: &mut S) {
        let state = self.state(s);
        if state.editor.text == state.model.text() {
            state.caret = (state.editor.anchor, state.editor.focus);
        }
    }

    fn key(&self, s: &mut S, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let state = self.state(s);
        if state.editor.is_composing() {
            return false;
        }
        let Some(press) = keys::press(ev, tx) else {
            return false;
        };
        let out = state.model.on_key(&press);
        self.carry(s, out, tx)
    }

    fn key_up(&self, s: &mut S, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if keys::release(ev, tx).is_none() {
            return false;
        }
        let out = self.state(s).model.on_key_up();
        self.carry(s, out, tx)
    }

    fn blur(&self, s: &mut S, tx: &mut Tx) {
        let out = self.state(s).model.on_blur();
        self.carry(s, out, tx);
    }

    fn assistive_step(&self, s: &mut S, delta: i32, tx: &mut Tx) {
        if tx.by_keys() {
            return;
        }
        let out = self.state(s).model.adjust(i64::from(delta));
        self.carry(s, out, tx);
    }

    fn assistive_set(&self, s: &mut S, value: f64, tx: &mut Tx) {
        let out = self.state(s).model.set_to(value);
        self.carry(s, out, tx);
    }

    fn hold(&self, s: &mut S, which: Stepper, d: &Drag, tx: &mut Tx) {
        let large = tx.mods().shift;
        match d.phase {
            Phase::Down => {
                if !self.state(s).model.can_step(which) {
                    return;
                }
                if tx.focused() != Some(self.keys.owner()) {
                    tx.focus(self.keys.owner(), false);
                }
                let out = self.state(s).model.press(which, large);
                self.carry(s, out, tx);
                if self.state(s).model.can_step(which) {
                    tx.drag_repeat_after(REPEAT_AFTER);
                }
            }
            Phase::Move if tx.drag_repeat() => {
                let on_it = (0.0..=d.w).contains(&d.x) && (0.0..=d.h).contains(&d.y);
                if on_it {
                    let out = self.state(s).model.repeat(which, large);
                    self.carry(s, out, tx);
                }
                if self.state(s).model.can_step(which) {
                    tx.drag_repeat_after(REPEAT_EVERY);
                }
            }
            Phase::Move => {}
            Phase::Up => {
                let end = match d.cancelled() {
                    true => DragEnd::Cancel,
                    false => DragEnd::Commit,
                };
                let out = self.state(s).model.release(end);
                self.carry(s, out, tx);
            }
        }
    }

    fn click(&self, s: &mut S, which: Stepper, tx: &mut Tx) {
        let pressed = self.state(s).model.press(which, false);
        self.carry(s, pressed, tx);
        let released = self.state(s).model.release(DragEnd::Commit);
        self.carry(s, released, tx);
    }

    fn carry(&self, s: &mut S, out: Outcome, tx: &mut Tx) -> bool {
        self.state(s).write_text();
        if let (Some(callback), Some(value)) = (&self.change, out.changed) {
            callback(s, value, tx);
        }
        if let (Some(callback), Some(value)) = (&self.commit, out.committed) {
            callback(s, value, tx);
        }
        out.handled
    }
}
