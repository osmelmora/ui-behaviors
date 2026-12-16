use std::rc::Rc;
use std::time::Duration;

use rune::{El, ElementInfo, LiveRegion, Tx};
use ui_behaviors::form::{Problem, Submit};

use crate::lens::Lens;

type Check<S> = Rc<dyn Fn(&S) -> Option<Problem>>;

/// A form over the app's [`ui_behaviors::Form`] in its root state `S`: it makes the form's
/// [`Field`]s and submits them. A cheap descriptor. Build it where needed, in `view` and in the
/// handler that submits.
///
/// The app keeps its values, its rules and its submit button. [`Form::submit`] says whether to go
/// ahead. A refused submit shows every field's error and moves focus, with its ring, to the
/// first field in error, which it scrolls into view. The errors it shows aren't announced, since
/// focus lands on the first and reads it. Where focus reads nothing, `submit` announces the error:
/// focus is on that field already, as after Enter in it, or lands on a control inside it, as on a
/// [`RadioGroup`](crate::RadioGroup)'s radio.
///
/// # Example
///
/// ```
/// use rune::{Cx, El, TextEdit, TextStyle, Tx, col, el, text, text_input};
/// use rune_ui_behaviors::ui_behaviors::{self, form::Problem};
/// use rune_ui_behaviors::{Field, Form, lens};
///
/// struct App {
///     form: ui_behaviors::Form<&'static str>,
///     email: TextEdit,
///     /// The address the server turned down.
///     bounced: Option<String>,
/// }
///
/// fn form() -> Form<App> {
///     Form::new(lens!(App => form))
/// }
///
/// fn email() -> Field<App> {
///     form()
///         .field("email", "Email")
///         .hint("We send the receipt here.")
///         .required(true)
///         .problem(|s: &App| {
///             if s.email.text.is_empty() {
///                 return Some(Problem::OnSubmit("Enter your email.".into()));
///             }
///             let bounced = s.bounced.as_ref() == Some(&s.email.text);
///             bounced.then(|| Problem::Now("That address doesn't work.".into()))
///         })
/// }
///
/// fn save(s: &mut App, tx: &mut Tx) {
///     if form().submit(s, &[email()], tx) {
///         // Send the form.
///     }
/// }
///
/// fn view(s: &App, _: &mut Cx<App>) -> El {
///     let email = email();
///     let input = text_input(&s.email, TextStyle::new(14.0, 400.0))
///         .single_line()
///         .key("email")
///         .label(email.name())
///         .on_edit(|s: &mut App| &mut s.email);
///     col()
///         .child(email.label(text(email.name().to_owned())))
///         .child(email.control(s, input))
///         .child(email.hint_part(text("We send the receipt here.")))
///         .children(email.error(s, |words| text(words.to_owned())))
///         .child(el().key("save").role("button").label("Save").on_press(save))
/// }
/// ```
///
/// Group the fields of one part of a form with `.role("group").label("Shipping address")` on the
/// element around them, and disable each field inside to disable the group.
pub struct Form<S> {
    lens: Lens<S, (), ui_behaviors::Form<&'static str>>,
}

impl<S> Clone for Form<S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S> Copy for Form<S> {}

impl<S: 'static> Form<S> {
    /// The form whose state `lens` reaches.
    pub fn new(lens: Lens<S, (), ui_behaviors::Form<&'static str>>) -> Self {
        Form { lens }
    }

    /// A field named `name` around the control whose element key is `control`, where focus goes.
    /// That is the widget's scope, or for a [`DatePicker`](crate::DatePicker) its input's key, as
    /// in `"due/input"`. Unique in the window.
    pub fn field(&self, control: &'static str, name: impl Into<String>) -> Field<S> {
        Field {
            form: *self,
            control,
            name: name.into(),
            hint: None,
            required: false,
            check: None,
        }
    }

    /// A person submits `fields`, given in reading order. `true` means go ahead: no field has a
    /// problem. Otherwise every error shows and focus goes to the first field in error. When a
    /// server turns the form down, store its answer where [`Field::problem`] reads it and call
    /// this again.
    ///
    /// Focus only goes to a control on screen. When the field is in a closed popover or another
    /// tab, open that in the same handler.
    pub fn submit(&self, s: &mut S, fields: &[Field<S>], tx: &mut Tx) -> bool {
        let problems: Vec<Option<Problem>> = fields.iter().map(|f| f.current(s)).collect();
        let found = fields.iter().zip(&problems);
        let submit = (self.lens.split)(s)
            .1
            .submit(found.map(|(field, problem)| (field.control, problem.as_ref())));
        let Submit::Refused { focus } = submit else {
            return true;
        };
        let was_there = tx.focus_within(focus);
        tx.focus(focus, true);
        // Rune moves focus without scrolling, unlike a browser.
        tx.scroll_into_view(focus);
        let field = fields.iter().find(|field| field.control == focus);
        match field.and_then(|field| field.shown(s)) {
            Some(words) if was_there => tx.announce(words, LiveRegion::Polite),
            Some(words) => announce_inside_a_group::<S>(focus, words, FRAMES_TO_LAND, tx),
            None => {}
        }
        false
    }

    /// The form starts over, as after the app cleared its values: errors that wait for a submit
    /// are hidden again.
    pub fn reset(&self, s: &mut S) {
        (self.lens.split)(s).1.reset();
    }
}

/// Frames a focus request has to land in, with room for a popover that opens for it.
const FRAMES_TO_LAND: u8 = 8;

/// Waits for focus to land in `control`, then announces `words` unless it landed on `control`
/// itself, which reads them. A control inside a group, such as a radio, doesn't carry the group's
/// description, and only where focus lands tells a group from a control.
fn announce_inside_a_group<S: 'static>(
    control: &'static str,
    words: String,
    frames: u8,
    tx: &mut Tx,
) {
    // A read that a read asks for runs in the next frame, and its `Tx` doesn't know the focus.
    tx.read_elements(move |_: &mut S, elements, tx| {
        let is_control = |e: &ElementInfo| e.key.as_deref() == Some(control);
        let focused = elements.iter().find(|e| e.focused);
        if focused.is_some_and(is_control) {
            return;
        }
        let parent = |e: &&ElementInfo| elements.get(e.parent?);
        if std::iter::successors(focused, parent).any(is_control) {
            tx.announce(words, LiveRegion::Polite);
        } else if frames > 0 {
            // A window at rest draws no next frame unasked.
            tx.wake_after(Duration::ZERO);
            announce_inside_a_group::<S>(control, words, frames - 1, tx);
        }
    });
}

/// A control's label, hint and error, from [`Form::field`]. It works on any finished control:
/// one of this crate's, a bare [`text_input`](rune::text_input), or the app's own.
///
/// [`Field::control`] adds the words a screen reader reads after the control's name, required
/// and invalid to the control's own element, once the widget made it. It adds no handler there
/// and no name, since every widget takes its name: pass it [`Field::name`].
///
/// | Widget | What to pass to [`Field::control`] |
/// | --- | --- |
/// | A bare `text_input` | The input, with `.label(field.name())` |
/// | [`NumberInput`](crate::NumberInput) | `parts.field` |
/// | [`DatePicker`](crate::DatePicker) | `parts.input`, and in a range `parts.end_input` from a field of its own or the same one |
/// | [`Combobox`](crate::Combobox) | `parts.field`, inside the `layout` closure |
/// | [`Select`](crate::Select), [`RadioGroup`](crate::RadioGroup) | What `view` returns |
/// | [`SegmentsInput`](crate::SegmentsInput), as [`DateInput`](crate::DateInput) | What `view` returns, which is the group: focus goes to its first segment |
/// | [`OtpInput`](crate::OtpInput) | The input that [`OtpInput::field`](crate::OtpInput::field) hands over |
/// | [`PasswordInput`](crate::PasswordInput) | `parts.field` |
///
/// Don't call it from the `.field(..)` of a `NumberInput`, a `DatePicker` or a `Combobox`: they
/// set their own invalid state afterwards, which would take this one away. Pass the control's
/// element, not a box around it, since required and invalid stay on the element they are set on. A
/// [`Combobox`](crate::Combobox) is named by its own label part and opens its list on a press
/// there, so place that one and leave [`Field::label`] out.
///
/// The label, the hint and the error are the kit's looks, keyed `field-label`, `field-hint` and
/// `field-error` under the control's key, as in `email/field-error`. The label takes one
/// slot, `on_press`.
///
/// Where this differs from vercel, beyond the model's differences ([`ui_behaviors::form`]):
///
/// - vercel finds the control inside the field and reads `required` and `disabled` from it. Here
///   the app says which element is the control and whether it is required, and gives a disabled
///   field no problem.
/// - A press on the label only focuses the control, a radio group's first radio that takes focus
///   even if another is checked. vercel's also presses a checkbox, a switch, a radio group and a
///   plain button. For a checkbox or a switch, put the app's own press on its label.
/// - vercel stays silent when a submit finds an error in the field that has focus. Here it is
///   announced, and so is the error of a group, whose focused radio doesn't read it.
/// - An error already there when its page appears in an open window is announced. vercel's first
///   render stays quiet.
/// - A control that names its description with `described_by` loses those words to a hint or an
///   error, since Rune reads a description before it. A [`Select`](crate::Select) with a tooltip
///   does, so under a field with either, a reader doesn't hear the tooltip.
pub struct Field<S> {
    form: Form<S>,
    control: &'static str,
    name: String,
    hint: Option<String>,
    required: bool,
    check: Option<Check<S>>,
}

impl<S: 'static> Field<S> {
    /// Words that help to fill the field in, read after the control's name.
    pub fn hint(mut self, words: impl Into<String>) -> Self {
        self.hint = Some(words.into());
        self
    }

    /// The control reads as required. The app's [`Field::problem`] says what is wrong while it is
    /// empty.
    pub fn required(mut self, required: bool) -> Self {
        self.required = required;
        self
    }

    /// What is wrong with the value now, and when that may show. Give a disabled field `None`.
    /// Default: never a problem.
    pub fn problem(mut self, check: impl Fn(&S) -> Option<Problem> + 'static) -> Self {
        self.check = Some(Rc::new(check));
        self
    }

    /// The field's name, for the control and the label's look.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The kit's label, wired: a press on it focuses the control. It is no Tab stop.
    pub fn label(&self, look: El) -> El {
        let control = self.control;
        look.key(self.part("label"))
            .focusable(false)
            // Pressing the label of the focused control would commit its text and come back.
            .preserve_focus_on_press(true)
            .on_press(move |_: &mut S, tx: &mut Tx| {
                let ring = tx.by_keys();
                tx.focus(control, ring);
            })
    }

    /// The finished control `el` with the hint and the error after its own description, and
    /// required and invalid while they hold. It leaves the control's own required and invalid as
    /// they are otherwise.
    pub fn control(&self, s: &S, el: El) -> El {
        let mut el = el;
        if let Some(hint) = &self.hint {
            el = el.append_control_description(hint);
        }
        if self.required {
            el = el.required(true);
        }
        match self.shown(s) {
            Some(words) => el.append_control_description(words).invalid(true),
            None => el,
        }
    }

    /// The kit's hint, keyed.
    pub fn hint_part(&self, look: El) -> El {
        look.key(self.part("hint"))
    }

    /// The kit's look of the error, `None` while none shows. A screen reader reads it politely as
    /// it appears or changes, but not the errors a submit brought up.
    pub fn error(&self, s: &S, look: impl FnOnce(&str) -> El) -> Option<El> {
        let words = self.shown(s)?;
        let form = (self.form.lens.read)(s).1;
        let live = match form.is_quiet(&self.control, &words) {
            true => LiveRegion::Off,
            false => LiveRegion::Polite,
        };
        // Named by the words alone: a status with no name of its own reads out an icon too.
        Some(
            look(&words)
                .key(self.part("error"))
                .role("status")
                .label(words)
                .live_region(live),
        )
    }

    fn part(&self, name: &str) -> String {
        format!("{}/field-{name}", self.control)
    }

    fn current(&self, s: &S) -> Option<Problem> {
        self.check.as_ref().and_then(|check| check(s))
    }

    fn shown(&self, s: &S) -> Option<String> {
        let problem = self.current(s);
        let form = (self.form.lens.read)(s).1;
        form.shown(problem.as_ref()).map(str::to_owned)
    }
}
