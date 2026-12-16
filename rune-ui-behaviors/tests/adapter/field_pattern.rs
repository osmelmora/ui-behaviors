use rune::{
    Cx, El, Env, Key, LiveRegion, Runtime, TextEdit, TextStyle, Tx, col, el, row, text, text_input,
};
use rune_ui_behaviors::testing::{
    ExpectedField, ExpectedLaterMistake, ExpectedMistake, FieldPattern, Pattern, PatternError,
    check_pattern,
};
use rune_ui_behaviors::{Field, Form, RadioGroup, lens};
use ui_behaviors::LayoutDirection;
use ui_behaviors::form::{Problem, Submit};

use crate::common::Fruit;

const EMAIL_HINT: &str = "We send the receipt here.";

#[derive(Clone, Copy, PartialEq)]
enum NegativeControl {
    /// The email input is named by its placeholder, not its field.
    OtherName,
    /// The app forgot `Field::control` on the email input.
    ControlForgotten,
    /// The email's error is described before its hint.
    ErrorBeforeHint,
    /// The email's field isn't said to be required.
    RequiredForgotten,
    /// The empty email's problem doesn't wait for a submit.
    ShownAtOnce,
    /// The email reads its error and not that it's invalid.
    InvalidForgotten,
    /// `submit` is given the fields last to first.
    ReadingOrderLost,
    /// The email's error is never live.
    LaterErrorSilent,
    /// The note's error, there from the start, is never live.
    AtOnceErrorSilent,
    /// Errors are always live.
    SubmitLoud,
    /// The app announces the email's error on a submit that also moves focus to it.
    SubmitAnnounces,
    /// The app moves focus itself, so nothing reads the error of the radio group it lands in.
    GroupErrorSilent,
    /// The email's error stays drawn after the value is right.
    ErrorStays,
    /// The app draws the email's error itself, with no name, so it reads out its icon too.
    IconReadOut,
    /// The email's error isn't placed.
    ErrorNotPlaced,
    /// The email's label is only text.
    LabelDead,
    /// The app takes a submit without asking whether it was refused.
    RefusalIgnored,
}

struct App {
    form: ui_behaviors::Form<&'static str>,
    email: TextEdit,
    note: TextEdit,
    speeds: Vec<Fruit>,
    speed: ui_behaviors::RadioGroup<&'static str>,
    accepted: usize,
    last_error: Option<String>,
    broken: Option<NegativeControl>,
}

fn form() -> Form<App> {
    Form::new(lens!(App => form))
}

fn email(s: &App) -> Field<App> {
    let required = s.broken != Some(NegativeControl::RequiredForgotten);
    form()
        .field("email", "Email")
        .hint(EMAIL_HINT)
        .required(required)
        .problem(|s: &App| {
            let email = &s.email.text;
            match email.as_str() {
                "" if s.broken == Some(NegativeControl::ShownAtOnce) => {
                    Some(Problem::Now("Enter your email".into()))
                }
                "" => Some(Problem::OnSubmit("Enter your email".into())),
                _ if email.contains(' ') => Some(Problem::OnSubmit("Take out the space".into())),
                _ => None,
            }
        })
}

fn note() -> Field<App> {
    form()
        .field("note", "Note")
        .problem(|s: &App| (s.note.text.len() > 3).then(|| Problem::Now("Too long".into())))
}

fn speed() -> Field<App> {
    form()
        .field("speed", "Delivery")
        .hint("Express takes a day")
        .problem(|s: &App| {
            let none = s.speed.checked().is_none();
            none.then(|| Problem::OnSubmit("Choose a speed".into()))
        })
}

fn submit(s: &mut App, tx: &mut Tx) {
    let mut fields = [email(s), note(), speed()];
    if s.broken == Some(NegativeControl::ReadingOrderLost) {
        fields.reverse();
    }
    let accepted = match s.broken {
        Some(NegativeControl::GroupErrorSilent) => submit_by_hand(s, tx),
        _ => form().submit(s, &fields, tx),
    };
    if s.broken == Some(NegativeControl::SubmitAnnounces)
        && let Some(words) = form_error(s)
    {
        tx.announce(words, LiveRegion::Polite);
    }
    s.last_error = form_error(s);
    if accepted || s.broken == Some(NegativeControl::RefusalIgnored) {
        s.accepted += 1;
    }
}

fn submit_by_hand(s: &mut App, tx: &mut Tx) -> bool {
    let wrong = |is_wrong: bool, words: &str| is_wrong.then(|| Problem::OnSubmit(words.into()));
    let problems = [
        ("email", wrong(s.email.text.is_empty(), "Enter your email")),
        ("note", wrong(s.note.text.len() > 3, "Too long")),
        (
            "speed",
            wrong(s.speed.checked().is_none(), "Choose a speed"),
        ),
    ];
    match s
        .form
        .submit(problems.iter().map(|(k, p)| (*k, p.as_ref())))
    {
        Submit::Accepted => true,
        Submit::Refused { focus } => {
            tx.focus(focus, true);
            false
        }
    }
}

fn form_error(s: &App) -> Option<String> {
    let mut words = None;
    email(s).error(s, |shown| {
        words = Some(shown.to_owned());
        el()
    });
    words
}

fn described(s: &App, input: El) -> El {
    let field = email(s);
    match (s.broken, form_error(s)) {
        (Some(NegativeControl::ControlForgotten), _) => input,
        (Some(NegativeControl::ErrorBeforeHint), Some(words)) => input
            .append_control_description(words)
            .append_control_description(EMAIL_HINT)
            .required(true)
            .invalid(true),
        (Some(NegativeControl::InvalidForgotten), Some(words)) => input
            .append_control_description(EMAIL_HINT)
            .append_control_description(words)
            .required(true),
        _ => field.control(s, input),
    }
}

fn error(s: &App, field: &Field<App>) -> Option<El> {
    let look = |words: &str| row().child(text("!")).child(text(words.to_owned()));
    let drawn = field.error(s, look);
    match s.broken {
        Some(NegativeControl::LaterErrorSilent) if field.name() == "Email" => {
            drawn.map(|e| e.live_region(LiveRegion::Off))
        }
        Some(NegativeControl::AtOnceErrorSilent) if field.name() == "Note" => {
            drawn.map(|e| e.live_region(LiveRegion::Off))
        }
        Some(NegativeControl::SubmitLoud) => drawn.map(|e| e.live_region(LiveRegion::Polite)),
        _ => drawn,
    }
}

fn email_error(s: &App) -> Option<El> {
    let stale = |words: &String| {
        text(words.clone())
            .key("email/field-error")
            .role("status")
            .label(words.clone())
    };
    let with_icon = |words: String| {
        row()
            .key("email/field-error")
            .role("status")
            .child(text("!"))
            .child(text(words))
    };
    match s.broken {
        Some(NegativeControl::ErrorNotPlaced) => None,
        Some(NegativeControl::ErrorStays) => {
            error(s, &email(s)).or_else(|| s.last_error.as_ref().map(stale))
        }
        Some(NegativeControl::IconReadOut) => form_error(s).map(with_icon),
        _ => error(s, &email(s)),
    }
}

fn input(edit: &TextEdit, key: &'static str, name: &str) -> El {
    text_input(edit, TextStyle::new(14.0, 400.0))
        .single_line()
        .key(key)
        .label(name)
        .size(160.0, 24.0)
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let (email, note, speed) = (email(s), note(), speed());
    let name = match s.broken {
        Some(NegativeControl::OtherName) => "ada@example.com",
        _ => email.name(),
    };
    let email_input = input(&s.email, "email", name).on_edit(|s: &mut App| &mut s.email);
    let note_input = input(&s.note, "note", note.name()).on_edit(|s: &mut App| &mut s.note);
    let radios = RadioGroup::new("speed", lens!(App => speeds, speed))
        .radio(|_, radio| text(radio.label.to_string()).size(80.0, 20.0))
        .view(s, cx, col(), speed.name(), LayoutDirection::LeftToRight);
    let email_label = match s.broken {
        Some(NegativeControl::LabelDead) => text("Email").key("email/field-label"),
        _ => email.label(text("Email")),
    };
    let save = el()
        .key("save")
        .role("button")
        .label("Save")
        .focusable(true)
        .size(80.0, 24.0)
        .on_press(submit);
    let accepted = el()
        .key("accepted")
        .role("status")
        .label(s.accepted.to_string())
        .size(40.0, 20.0);
    col()
        .size(400.0, 400.0)
        .child(email_label.size(160.0, 20.0))
        .child(described(s, email_input))
        .child(email.hint_part(text(EMAIL_HINT)))
        .children(email_error(s))
        .child(note.label(text("Note")).size(160.0, 20.0))
        .child(note.control(s, note_input))
        .children(error(s, &note))
        .child(speed.label(text("Delivery")).size(160.0, 20.0))
        .child(speed.control(s, radios))
        .children(error(s, &speed))
        .child(save)
        .child(accepted)
}

fn run(broken: Option<NegativeControl>) -> Runtime<App> {
    let app = App {
        form: ui_behaviors::Form::new(),
        email: TextEdit::default(),
        note: TextEdit::new("Gift"),
        speeds: vec![
            Fruit::from(("Standard", true)),
            Fruit::from(("Express", true)),
        ],
        speed: ui_behaviors::RadioGroup::new(),
        accepted: 0,
        last_error: None,
        broken,
    };
    let mut rt = Runtime::new(app, view, (400.0, 400.0), Env::default());
    rt.frame(0.0);
    rt
}

fn field(key: &str, role: &str, name: &str, mistake: ExpectedMistake) -> ExpectedField {
    ExpectedField {
        control_key: key.into(),
        role: role.into(),
        name: name.into(),
        hint: None,
        required: false,
        label_key: Some(format!("{key}/field-label")),
        error_key: format!("{key}/field-error"),
        focus_key: key.into(),
        mistake: Some(mistake),
    }
}

fn typed(text: &str) -> Vec<Key> {
    vec![Key::Text(text.into())]
}

fn pattern() -> Pattern {
    let mistake = |words: &str, fix| ExpectedMistake {
        words: words.into(),
        at_once: false,
        fix,
        later: None,
    };
    let email = ExpectedMistake {
        later: Some(ExpectedLaterMistake {
            keys: typed(" "),
            words: "Take out the space".into(),
            fix: vec![Key::Backspace],
        }),
        ..mistake("Enter your email", typed("ada@example.com"))
    };
    let note = ExpectedMistake {
        at_once: true,
        ..mistake("Too long", vec![Key::End, Key::Backspace])
    };
    let fields = vec![
        ExpectedField {
            hint: Some(EMAIL_HINT.into()),
            required: true,
            ..field("email", "text-input", "Email", email)
        },
        field("note", "text-input", "Note", note),
        ExpectedField {
            hint: Some("Express takes a day".into()),
            focus_key: "speed/row/Standard".into(),
            ..field(
                "speed",
                "radio-group",
                "Delivery",
                mistake("Choose a speed", typed(" ")),
            )
        },
    ];
    Pattern::Field(Box::new(FieldPattern {
        fields,
        submit_key: "save".into(),
        accepted_key: "accepted".into(),
    }))
}

fn fails_at(broken: NegativeControl, step: &str) {
    let mut rt = run(Some(broken));
    match check_pattern(&mut rt, pattern()) {
        Err(PatternError::Assertion { step: at, .. }) => {
            assert!(at.starts_with(step), "failed at {at:?}, not {step:?}");
        }
        other => panic!("the broken form passed: {other:?}"),
    }
}

#[test]
fn a_form_with_text_inputs_and_a_radio_group() {
    match check_pattern(&mut run(None), pattern()) {
        Ok(report) => assert!(report.assertions > 200, "{}", report.assertions),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_control_named_by_something_else_fails() {
    fails_at(NegativeControl::OtherName, "start: email's role and name");
}

#[test]
fn a_control_the_field_never_met_fails() {
    fails_at(
        NegativeControl::ControlForgotten,
        "start: email's description ends in its hint, then its error",
    );
}

#[test]
fn an_error_read_before_the_hint_fails() {
    fails_at(
        NegativeControl::ErrorBeforeHint,
        "a submit with Email the first in error: email's description ends in its hint",
    );
}

#[test]
fn a_required_field_that_reads_optional_fails() {
    fails_at(
        NegativeControl::RequiredForgotten,
        "start: email is required",
    );
}

#[test]
fn an_error_shown_before_it_should_be_fails() {
    fails_at(
        NegativeControl::ShownAtOnce,
        "start: email's description ends in its hint, then its error",
    );
}

#[test]
fn an_error_on_a_control_that_reads_valid_fails() {
    fails_at(
        NegativeControl::InvalidForgotten,
        "a submit with Email the first in error: email is invalid",
    );
}

#[test]
fn focus_on_the_last_field_in_error_fails() {
    fails_at(
        NegativeControl::ReadingOrderLost,
        "a submit with Email the first in error: focus and its ring",
    );
}

#[test]
fn a_later_error_nobody_announces_fails() {
    fails_at(
        NegativeControl::LaterErrorSilent,
        "a later mistake in Email: email/field-error is announced",
    );
}

#[test]
fn an_error_there_from_the_start_that_nobody_announces_fails() {
    fails_at(
        NegativeControl::AtOnceErrorSilent,
        "start: note/field-error is announced",
    );
}

#[test]
fn an_error_the_app_announces_over_the_focus_move_fails() {
    fails_at(
        NegativeControl::SubmitAnnounces,
        "a submit with Email the first in error: what the submit announces",
    );
}

#[test]
fn a_group_whose_error_nothing_reads_fails() {
    fails_at(
        NegativeControl::GroupErrorSilent,
        "a submit with Delivery the first in error: what the submit announces",
    );
}

#[test]
fn errors_a_submit_announces_over_the_focus_move_fail() {
    fails_at(
        NegativeControl::SubmitLoud,
        "a submit with Email the first in error: email/field-error is announced",
    );
}

#[test]
fn an_error_that_outlives_its_mistake_fails() {
    fails_at(
        NegativeControl::ErrorStays,
        "Email put right: email/field-error's role and words",
    );
}

#[test]
fn an_error_that_reads_out_its_icon_fails() {
    fails_at(
        NegativeControl::IconReadOut,
        "a submit with Email the first in error: email/field-error's role and words",
    );
}

#[test]
fn an_error_that_is_never_drawn_fails() {
    fails_at(
        NegativeControl::ErrorNotPlaced,
        "a submit with Email the first in error: email/field-error's role and words",
    );
}

#[test]
fn a_label_that_focuses_nothing_fails() {
    fails_at(
        NegativeControl::LabelDead,
        "a press on email/field-label: focus and its ring",
    );
}

#[test]
fn a_form_that_takes_a_refused_submit_fails() {
    fails_at(
        NegativeControl::RefusalIgnored,
        "a submit with Email the first in error: submits taken",
    );
}
