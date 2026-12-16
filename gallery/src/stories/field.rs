use rune::{Cx, El, Key, TextEdit, Tx, col, oklch, row, text, text_input};
use rune_ui_behaviors::testing::{
    ExpectedField, ExpectedLaterMistake, ExpectedMistake, FieldPattern, Pattern,
};
use rune_ui_behaviors::{Field, Form, RadioGroup, lens};
use ui_behaviors::form::Problem;
use ui_behaviors::{Item, LayoutDirection};

use super::radio::radio_look;
use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

const EMAIL_HINT: &str = "We send the receipt here.";
const DELIVERY_HINT: &str = "Overnight arrives by 10.";
const NO_EMAIL: &str = "Enter your email.";
const NO_AT: &str = "Include an @ in the email.";
const BOUNCED: &str = "Mail to that address came back.";
const NO_POSTCODE: &str = "Enter a postcode.";
const NO_DELIVERY: &str = "Choose a delivery.";

struct Speed(&'static str);

impl Item for Speed {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.0
    }
    fn label(&self) -> &str {
        self.0
    }
}

pub struct FieldStory {
    form: ui_behaviors::Form<&'static str>,
    email: TextEdit,
    postcode: TextEdit,
    speeds: Vec<Speed>,
    speed: ui_behaviors::RadioGroup<&'static str>,
    /// The address the server turned down.
    bounced: Option<&'static str>,
    sent: usize,
    slot: Slot,
}

staged!(FieldStory);

fn shipping() -> FieldStory {
    FieldStory {
        form: ui_behaviors::Form::new(),
        email: TextEdit::default(),
        postcode: TextEdit::default(),
        speeds: ["Standard", "Overnight"].map(Speed).into(),
        speed: ui_behaviors::RadioGroup::new(),
        bounced: None,
        sent: 0,
        slot: Slot::default(),
    }
}

fn server_error() -> FieldStory {
    let mut s = FieldStory {
        email: TextEdit::new("ada@example.co"),
        postcode: TextEdit::new("94107"),
        bounced: Some("ada@example.co"),
        ..shipping()
    };
    s.speed.check(&s.speeds, &"Standard");
    s
}

fn form() -> Form<FieldStory> {
    Form::new(lens!(FieldStory => form))
}

fn email() -> Field<FieldStory> {
    form()
        .field("email", "Email")
        .hint(EMAIL_HINT)
        .required(true)
        .problem(|s: &FieldStory| {
            let email = s.email.text.as_str();
            if email.is_empty() {
                Some(Problem::OnSubmit(NO_EMAIL.into()))
            } else if !email.contains('@') {
                Some(Problem::OnSubmit(NO_AT.into()))
            } else if s.bounced == Some(email) {
                Some(Problem::Now(BOUNCED.into()))
            } else {
                None
            }
        })
}

fn postcode() -> Field<FieldStory> {
    form()
        .field("postcode", "Postcode")
        .required(true)
        .problem(|s: &FieldStory| {
            let empty = s.postcode.text.is_empty();
            empty.then(|| Problem::OnSubmit(NO_POSTCODE.into()))
        })
}

fn delivery() -> Field<FieldStory> {
    form()
        .field("delivery", "Delivery")
        .hint(DELIVERY_HINT)
        .required(true)
        .problem(|s: &FieldStory| {
            let unchosen = s.speed.checked().is_none();
            unchosen.then(|| Problem::OnSubmit(NO_DELIVERY.into()))
        })
}

fn submit(s: &mut FieldStory, tx: &mut Tx) {
    if form().submit(s, &[email(), postcode(), delivery()], tx) {
        s.sent += 1;
    }
}

/// The label, the control, the hint and the error, one under the other.
fn laid_out(
    s: &FieldStory,
    cx: &Cx<FieldStory>,
    field: &Field<FieldStory>,
    hint: &str,
    control: El,
) -> El {
    let p = look::pal(cx);
    let red = oklch(if cx.system_dark() { 0.72 } else { 0.5 }, 0.18, 27.0);
    let label = row().child(field.label(look::label(p, field.name())));
    col()
        .gap(4.0)
        .child(label)
        .child(field.control(s, control))
        .children((!hint.is_empty()).then(|| field.hint_part(look::caption(p, hint))))
        .children(field.error(s, |words| {
            row()
                .gap(5.0)
                .center_y()
                .child(text("!").font(look::SMALL_STRONG).color(red))
                .child(text(words.to_owned()).font(look::SMALL).color(red))
        }))
}

fn input(p: Pal, edit: &TextEdit, field: &Field<FieldStory>, key: &'static str) -> El {
    look::field(p, text_input(edit, look::BODY).single_line())
        .w(280.0)
        .key(key)
        .label(field.name())
}

fn view(s: &FieldStory, cx: &mut Cx<FieldStory>) -> El {
    let p = look::pal(cx);
    let (email, postcode, delivery) = (email(), postcode(), delivery());
    let email_input =
        input(p, &s.email, &email, "email").on_edit(|s: &mut FieldStory| &mut s.email);
    let postcode_input =
        input(p, &s.postcode, &postcode, "postcode").on_edit(|s: &mut FieldStory| &mut s.postcode);
    let radios = RadioGroup::new("delivery", lens!(FieldStory => speeds, speed))
        .radio(move |_, radio| radio_look(p, radio))
        .view(
            s,
            cx,
            row().gap(8.0),
            delivery.name(),
            LayoutDirection::LeftToRight,
        );
    let group = col()
        .key("shipping")
        .role("group")
        .label("Shipping")
        .gap(14.0)
        .child(laid_out(s, cx, &email, EMAIL_HINT, email_input))
        .child(laid_out(s, cx, &postcode, "", postcode_input))
        .child(laid_out(s, cx, &delivery, DELIVERY_HINT, radios));
    let save = look::stop::<FieldStory>(p, "save", "Save")
        .default_button()
        .on_press(submit);
    look::page(p, "Field", "Each control reads its label, hint and error. Errors wait for Save, which goes to the first field in error. From then on an error shows and clears as its value changes.")
        .child(row().child(look::stop::<FieldStory>(p, "before", "Before")))
        .child(group)
        .child(row().child(save))
        .child(look::readouts().child(look::readout(p, "sent", "Sent", s.sent)))
}

fn expected(key: &str, role: &str, name: &str, hint: Option<&str>) -> ExpectedField {
    ExpectedField {
        control_key: key.into(),
        role: role.into(),
        name: name.into(),
        hint: hint.map(str::to_owned),
        required: true,
        label_key: Some(format!("{key}/field-label")),
        error_key: format!("{key}/field-error"),
        focus_key: key.into(),
        mistake: None,
    }
}

fn pattern(s: &FieldStory) -> Pattern {
    let typed = |text: &str| vec![Key::Text(text.into())];
    let waits = |words: &str, fix| ExpectedMistake {
        words: words.into(),
        at_once: false,
        fix,
        later: None,
    };
    let mut email = expected("email", "text-input", "Email", Some(EMAIL_HINT));
    let mut postcode = expected("postcode", "text-input", "Postcode", None);
    let mut delivery = expected("delivery", "radio-group", "Delivery", Some(DELIVERY_HINT));
    delivery.focus_key = "delivery/row/Standard".into();
    if s.bounced.is_some() {
        email.mistake = Some(ExpectedMistake {
            at_once: true,
            ..waits(BOUNCED, vec![Key::End, Key::Text("m".into())])
        });
    } else {
        email.mistake = Some(ExpectedMistake {
            later: Some(ExpectedLaterMistake {
                keys: vec![Key::Backspace; 2],
                words: NO_AT.into(),
                fix: typed("@b"),
            }),
            ..waits(NO_EMAIL, typed("ada@b"))
        });
        postcode.mistake = Some(waits(NO_POSTCODE, typed("94107")));
        delivery.mistake = Some(waits(NO_DELIVERY, typed(" ")));
    }
    Pattern::Field(Box::new(FieldPattern {
        fields: vec![email, postcode, delivery],
        submit_key: "save".into(),
        accepted_key: "sent".into(),
    }))
}

const SHIPPING_SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to the email"),
    Step::key(Press::Enter, "Enter saves, and every error shows").hold(1.4),
    Step::key(Press::Text("ada"), "Typing changes the error"),
    Step::key(
        Press::Text("@example.com"),
        "A right value takes the error away",
    ),
    Step::key(Press::Enter, "Enter goes to the next field in error"),
    Step::key(Press::Text("94107"), "Type a postcode"),
    Step::key(Press::Enter, "Enter goes to the delivery"),
    Step::key(Press::Space, "Space chooses Standard"),
    Step::key(Press::Enter, "Enter sends the form"),
];

const SERVER_ERROR_SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to the email the server turned down"),
    Step::key(Press::End, "End"),
    Step::key(Press::Text("m"), "A changed address takes the error away"),
    Step::key(Press::Enter, "Enter sends the form"),
];

pub static DEF: Def<FieldStory> = Def {
    path: "Inputs/Field",
    init: shipping,
    view,
    poll: None,
    size: (720.0, 520.0),
    widget: "shipping",
    variants: &[
        Variant {
            name: "Shipping",
            apply: |_| {},
            start: "before",
            script: SHIPPING_SCRIPT,
            pattern: Some(pattern),
        },
        Variant {
            name: "Server error",
            apply: |s| *s = server_error(),
            start: "before",
            script: SERVER_ERROR_SCRIPT,
            pattern: Some(pattern),
        },
    ],
};
