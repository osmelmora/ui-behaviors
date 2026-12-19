//! `Form` and `Field` around every control this crate ships, driven through Rune: what each
//! control's node says before and after a refused submit, where focus goes, what is announced,
//! and what a press on a label does.

use crate::common;

use std::num::NonZeroU8;

use common::Fruit;
use common::drive::{
    FRAME, click, focus, focused, has, listening, node, plain, read_out, rect, resting, states,
    typed,
};
use rune::{
    Cx, El, Env, Key, KeyEvent, Runtime, ScrollSpec, TextEdit, TextStyle, Transition, Tx, col, el,
    row, text, text_input,
};
use rune_ui_behaviors::{
    Combobox, ComboboxState, DateInput, DatePicker, DatePickerState, Field, Form, Layer,
    NumberInput, NumberInputState, OtpInput, OtpInputState, PasswordInput, PasswordInputState,
    RadioGroup, SegmentsInputState, Select, Window, lens, window,
};
use ui_behaviors::calendar::{Calendar, Config, Mode, RangeRules, Value as Dates};
use ui_behaviors::combobox::{self, Value};
use ui_behaviors::date::{Date, FieldOrder, Month};
use ui_behaviors::form::Problem;
use ui_behaviors::number::{Grid, Separators};
use ui_behaviors::otp::{Charset, Otp};
use ui_behaviors::segments::{Layout, Segments};
use ui_behaviors::{LayoutDirection, Overlays};

const WINDOW: Window<App> = window!(App => overlays);

/// Each field in reading order: its control's key, its name, and the widget's own description.
const FIELDS: [(&str, &str, &str); 10] = [
    ("email", "Email", ""),
    ("quantity", "Quantity", ""),
    ("due/input", "Start date", "YYYY-MM-DD"),
    ("due/end-input", "End date", "YYYY-MM-DD"),
    ("birthday", "Birthday", ""),
    ("fruit", "Fruit", ""),
    ("size", "Size", ""),
    ("speed", "Delivery", ""),
    ("password", "Password", ""),
    ("code", "Code", ""),
];

struct App {
    overlays: Overlays,
    form: ui_behaviors::Form<&'static str>,
    email: TextEdit,
    quantity: NumberInputState,
    due: DatePickerState,
    birthday: SegmentsInputState<Date>,
    fruits: Vec<Fruit>,
    fruit: ComboboxState<&'static str>,
    size: ui_behaviors::Select<&'static str>,
    speed: ui_behaviors::RadioGroup<&'static str>,
    password: PasswordInputState,
    code: OtpInputState,
    /// What is wrong with each field now, as the app's rules would say.
    problems: Vec<(&'static str, Problem)>,
    accepted: usize,
    commits: usize,
    email_disabled: bool,
    web_focus: bool,
    /// The delivery isn't on the page, as behind another tab.
    speed_away: bool,
    /// The page scrolls in a viewport too short for it.
    scrolls: bool,
    /// An input of its own, keyed under the email's key.
    confirmation: TextEdit,
}

fn form() -> Form<App> {
    Form::new(lens!(App => form))
}

fn field(control: &'static str) -> Field<App> {
    let name = FIELDS.iter().find(|(key, ..)| *key == control).unwrap().1;
    form()
        .field(control, name)
        .hint(format!("Hint for {name}"))
        .required(true)
        .problem(move |s: &App| {
            let found = s.problems.iter().find(|(key, _)| *key == control);
            found.map(|(_, problem)| problem.clone())
        })
}

fn quantity() -> NumberInput<App> {
    NumberInput::new("quantity", lens!(App => quantity))
        .field(|_, field| field.size(80.0, 24.0))
        .on_commit(|s: &mut App, _, _: &mut Tx| s.commits += 1)
}

fn due() -> DatePicker<App> {
    DatePicker::new("due", WINDOW, lens!(App => due))
        .transition(Transition::none())
        .field(|_, field| field.size(120.0, 24.0))
}

fn birthday() -> DateInput<App> {
    DateInput::new("birthday", lens!(App => birthday))
        .label(field("birthday").name())
        .segment(|_, _, field| field.size(40.0, 24.0))
}

fn fruit() -> Combobox<App, Vec<Fruit>> {
    Combobox::new("fruit", WINDOW, lens!(App => fruits, fruit))
        .transition(Transition::none())
        .field(|_, field| field.size(120.0, 24.0))
}

fn size() -> Select<App, Vec<Fruit>> {
    Select::new("size", WINDOW, lens!(App => fruits, size))
        .trigger(|_, _| text("Pick one").size(120.0, 24.0))
        .transition(Transition::none())
}

fn speed() -> RadioGroup<App, Vec<Fruit>> {
    RadioGroup::new("speed", lens!(App => fruits, speed))
        .radio(|_, radio| text(radio.label.to_string()).size(80.0, 20.0))
}

fn password() -> PasswordInput<App> {
    PasswordInput::new("password", lens!(App => password)).field(|_, field| field.size(120.0, 24.0))
}

fn code() -> OtpInput<App> {
    OtpInput::new("code", lens!(App => code))
        .label(field("code").name())
        .field(|s, input| field("code").control(s, input))
        .slot(|_, _| el().size(20.0, 24.0))
}

fn submit(s: &mut App, tx: &mut Tx) {
    let fields = FIELDS.map(|(control, ..)| field(control));
    if form().submit(s, &fields, tx) {
        s.accepted += 1;
    }
}

/// The label, what `control` draws, the hint and the error, as a kit lays a field out.
fn laid_out(s: &App, control: &'static str, drawn: El) -> El {
    let field = field(control);
    // The combobox places its own label.
    let label = (control != "fruit").then(|| field.label(text(field.name().to_owned()).h(16.0)));
    col()
        .children(label)
        .child(drawn)
        .child(field.hint_part(text("A hint")))
        .children(field.error(s, |words| {
            row().child(text("!")).child(text(words.to_owned()))
        }))
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    if s.web_focus {
        cx.web_focus();
    }
    let mut layer = Layer::new(WINDOW, s);
    let email = text_input(&s.email, TextStyle::new(14.0, 400.0))
        .single_line()
        .key("email")
        .label(field("email").name())
        .size(120.0, 24.0)
        .disabled(s.email_disabled)
        .on_edit(|s: &mut App| &mut s.email);
    let email = field("email").control(s, email);
    let number = quantity().view(s, cx, field("quantity").name()).field;
    let number = field("quantity").control(s, number);
    let dates = due().view(s, cx, &mut layer);
    let start = field("due/input").control(s, dates.input);
    let end = field("due/end-input").control(s, dates.end_input.expect("a range"));
    let birthday = birthday().view(s, cx, &layer);
    let birthday = field("birthday").control(s, birthday);
    let fruit = fruit().view(s, cx, text("Fruit"), &mut layer, |parts| {
        row()
            .child(parts.label)
            .child(field("fruit").control(s, parts.field))
    });
    let size = size().view(s, cx, field("size").name(), &mut layer);
    let size = field("size").control(s, size);
    let dir = LayoutDirection::LeftToRight;
    let speed = speed().view(s, cx, row(), field("speed").name(), dir);
    let speed = field("speed").control(s, speed);
    let password = password().view(s, cx, field("password").name()).field;
    let password = field("password").control(s, password);
    let save = el()
        .key("save")
        .role("button")
        .label("Save")
        .focusable(true)
        .size(80.0, 24.0)
        .default_button()
        .on_press(submit);
    let confirmation = text_input(&s.confirmation, TextStyle::new(14.0, 400.0))
        .single_line()
        .key("email/confirmation")
        .label("Confirm email")
        .size(120.0, 24.0)
        .on_edit(|s: &mut App| &mut s.confirmation);
    let page = match s.scrolls {
        true => col()
            .key("viewport")
            .size(600.0, 150.0)
            .scroll(ScrollSpec::default()),
        false => col().size(600.0, 900.0),
    };
    let page = page
        .child(laid_out(s, "email", email))
        .child(laid_out(s, "quantity", number))
        .child(laid_out(s, "due/input", start))
        .child(laid_out(s, "due/end-input", end))
        .child(laid_out(s, "birthday", birthday))
        .child(laid_out(s, "fruit", fruit))
        .child(laid_out(s, "size", size))
        .children((!s.speed_away).then(|| laid_out(s, "speed", speed)))
        .child(laid_out(s, "password", password))
        .child(laid_out(s, "code", code().view(s, cx, dir)))
        .child(confirmation)
        .child(save);
    layer
        .mount(col().size(600.0, 900.0).child(page))
        .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
}

fn app() -> App {
    let fruits: Vec<Fruit> = [("Apple", true), ("Pear", true)].map(Fruit::from).into();
    let config = combobox::Config::default();
    let fruit = combobox::Combobox::new(&fruits, Value::Empty, config).unwrap();
    let grid = Grid::new(1.0, 99.0, 1.0).unwrap();
    let separators = Separators::new('.', None).unwrap();
    let quantity = ui_behaviors::NumberInput::new(grid, separators, 5.0).unwrap();
    let mode = Mode::Range(RangeRules::default());
    let calendar = Calendar::new(
        Config {
            mode,
            ..Config::default()
        },
        Dates::Range(None),
        Month::new(2026, 10).unwrap(),
    );
    let due = ui_behaviors::DatePicker::new(calendar.unwrap()).unwrap();
    App {
        overlays: Overlays::new(),
        form: ui_behaviors::Form::new(),
        email: TextEdit::default(),
        quantity: NumberInputState::new(quantity),
        due: DatePickerState::new(due),
        birthday: SegmentsInputState::new(Segments::new(Layout::date(FieldOrder::Mdy, "/"), None)),
        fruit: ComboboxState::new(fruit),
        size: ui_behaviors::Select::new(None),
        speed: ui_behaviors::RadioGroup::new(),
        fruits,
        password: PasswordInputState::new(),
        code: OtpInputState::new(Otp::new(NonZeroU8::new(4).unwrap(), Charset::Digits, "")),
        problems: Vec::new(),
        accepted: 0,
        commits: 0,
        email_disabled: false,
        web_focus: false,
        speed_away: false,
        scrolls: false,
        confirmation: TextEdit::default(),
    }
}

fn run(app: App) -> Runtime<App> {
    let mut rt = Runtime::new(app, view, (600.0, 900.0), Env::default());
    rt.poll = Some(|s: &mut App, now, tx| {
        WINDOW.poll_with(s, now, tx, &[&|s, now, tx| fruit().poll(s, now, tx)])
    });
    rt.on_key = Some(|s: &mut App, ev: &KeyEvent, tx: &mut Tx| WINDOW.on_key(s, ev, tx));
    rt.set_full_keyboard_access(true);
    rt.frame(0.0);
    rt.frame(FRAME);
    rt
}

fn with(problems: &[(&'static str, Problem)]) -> Runtime<App> {
    run(App {
        problems: problems.to_vec(),
        ..app()
    })
}

fn on_submit(control: &'static str) -> (&'static str, Problem) {
    (control, Problem::OnSubmit("Fill this in".into()))
}

fn change(rt: &mut Runtime<App>, problems: &[(&'static str, Problem)]) {
    let problems = problems.to_vec();
    rt.update(move |s, _| s.problems = problems);
    rt.frame(FRAME);
}

fn description(rt: &Runtime<App>, control: &str) -> String {
    node(rt, control)["description"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

fn is(rt: &Runtime<App>, key: &str, state: &str) -> bool {
    states(&node(rt, key)).contains(&state)
}

fn joined(words: &[&str]) -> String {
    let said: Vec<&str> = words.iter().copied().filter(|w| !w.is_empty()).collect();
    said.join(". ")
}

/// What `control` reads with no error, then once a submit refused it, and that focus goes to
/// `lands_on`.
fn reads_its_field(control: &'static str, lands_on: &str) {
    let &(_, name, own) = FIELDS.iter().find(|(key, ..)| *key == control).unwrap();
    let hint = format!("Hint for {name}");
    let error = format!("{control}/field-error");
    let mut rt = with(&[on_submit(control)]);
    let read = node(&rt, control);
    assert_eq!(read["name"], name);
    assert_eq!(description(&rt, control), joined(&[own, &hint]));
    assert!(is(&rt, control, "required"), "{read}");
    assert!(!is(&rt, control, "invalid"), "{read}");
    assert!(!has(&rt, &error), "no error before a submit");

    click(&mut rt, "save");
    let read = node(&rt, control);
    assert_eq!(read["name"], name);
    assert_eq!(
        description(&rt, control),
        joined(&[own, &hint, "Fill this in"])
    );
    assert!(is(&rt, control, "required"), "{read}");
    assert!(is(&rt, control, "invalid"), "{read}");
    assert_eq!(node(&rt, &error)["name"], "Fill this in");
    assert_eq!(focused(&rt), format!("{lands_on}(ring)"));
    assert_eq!(rt.state.accepted, 0);

    change(&mut rt, &[]);
    assert_eq!(description(&rt, control), joined(&[own, &hint]));
    assert!(!is(&rt, control, "invalid"));
    assert!(!has(&rt, &error));
    click(&mut rt, "save");
    assert_eq!(rt.state.accepted, 1);
}

#[test]
fn a_bare_text_input_reads_its_field() {
    reads_its_field("email", "email");
}

#[test]
fn a_number_input_reads_its_field() {
    reads_its_field("quantity", "quantity");
}

#[test]
fn a_date_picker_reads_a_field_on_each_input_after_the_format_to_type() {
    reads_its_field("due/input", "due/input");
    reads_its_field("due/end-input", "due/end-input");
}

#[test]
fn a_date_input_reads_its_field_on_its_group_and_takes_focus_on_its_first_segment() {
    reads_its_field("birthday", "birthday/month");

    let mut rt = with(&[on_submit("birthday")]);
    let mut reader = listening(&mut rt);
    click(&mut rt, "save");
    assert_eq!(description(&rt, "birthday/month"), "Empty");
    assert_eq!(read_out(&mut rt, &mut reader), ["Fill this in"]);
}

#[test]
fn a_combobox_reads_its_field() {
    reads_its_field("fruit", "fruit");
}

#[test]
fn a_select_reads_its_field() {
    reads_its_field("size", "size");
}

#[test]
fn a_radio_group_reads_its_field_and_takes_focus_on_its_first_radio() {
    reads_its_field("speed", "speed/row/Apple");
}

#[test]
fn a_password_input_reads_its_field() {
    reads_its_field("password", "password");
}

#[test]
fn an_otp_input_reads_its_field() {
    reads_its_field("code", "code");
}

#[test]
fn a_refused_submit_shows_every_error_and_goes_to_the_first_field_in_reading_order() {
    let mut rt = with(&[on_submit("code"), on_submit("size"), on_submit("fruit")]);
    click(&mut rt, "save");
    assert_eq!(focused(&rt), "fruit(ring)");
    for control in ["fruit", "size", "code"] {
        assert!(is(&rt, control, "invalid"), "{control}");
        let error = format!("{control}/field-error");
        assert!(has(&rt, &error), "{control}");
        assert!(!is(&rt, &error, "live-polite"), "focus reads the first");
    }
    assert!(!is(&rt, "email", "invalid"));

    change(&mut rt, &[on_submit("code")]);
    click(&mut rt, "save");
    assert_eq!(focused(&rt), "code(ring)");
}

#[test]
fn a_problem_for_now_shows_before_any_submit_and_is_announced() {
    let mut rt = with(&[]);
    change(
        &mut rt,
        &[("email", Problem::Now("Use a work address".into()))],
    );
    assert!(is(&rt, "email", "invalid"));
    assert_eq!(
        description(&rt, "email"),
        "Hint for Email. Use a work address"
    );
    assert!(is(&rt, "email/field-error", "live-polite"));
    assert_eq!(focused(&rt), "", "focus stays where the person left it");
}

#[test]
fn an_error_that_changes_after_a_submit_is_announced_and_the_one_it_found_is_not() {
    let mut rt = with(&[on_submit("email")]);
    click(&mut rt, "save");
    assert!(!is(&rt, "email/field-error", "live-polite"));
    change(&mut rt, &[("email", Problem::OnSubmit("Add an @".into()))]);
    assert_eq!(node(&rt, "email/field-error")["name"], "Add an @");
    assert!(is(&rt, "email/field-error", "live-polite"));
}

#[test]
fn a_servers_answer_moves_focus_on_the_second_submit() {
    let mut rt = with(&[]);
    click(&mut rt, "save");
    assert_eq!(rt.state.accepted, 1, "the form went to the server");
    rt.update(|s, tx| {
        s.problems = vec![("email", Problem::Now("That email is taken".into()))];
        submit(s, tx);
    });
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(rt.state.accepted, 1);
    assert_eq!(focused(&rt), "email(ring)");
    assert_eq!(
        description(&rt, "email"),
        "Hint for Email. That email is taken"
    );
    assert!(!is(&rt, "email/field-error", "live-polite"));
}

#[test]
fn enter_in_the_field_in_error_announces_the_error_since_focus_is_there_already() {
    let mut rt = with(&[on_submit("email"), on_submit("code")]);
    focus(&mut rt, "email");
    let mut reader = listening(&mut rt);
    plain(&mut rt, Key::Enter);
    assert_eq!(focused(&rt), "email(ring)");
    assert_eq!(read_out(&mut rt, &mut reader), ["Fill this in"]);

    // From the button, focus moves to the field, which reads its error itself.
    let mut rt = with(&[on_submit("email"), on_submit("code")]);
    focus(&mut rt, "save");
    let mut reader = listening(&mut rt);
    plain(&mut rt, Key::Enter);
    assert_eq!(focused(&rt), "email(ring)");
    assert_eq!(read_out(&mut rt, &mut reader), [""; 0]);
}

#[test]
fn a_refused_submit_announces_a_radio_groups_error_once_since_its_radio_reads_none_of_it() {
    let mut rt = with(&[on_submit("speed"), on_submit("code")]);
    focus(&mut rt, "save");
    let mut reader = listening(&mut rt);
    click(&mut rt, "save");
    assert_eq!(focused(&rt), "speed/row/Apple(ring)");
    assert_eq!(description(&rt, "speed/row/Apple"), "");
    assert_eq!(read_out(&mut rt, &mut reader), ["Fill this in"]);
}

#[test]
fn a_radio_groups_error_is_announced_in_a_window_that_draws_only_the_frames_it_asks_for() {
    let mut rt = with(&[on_submit("speed")]);
    let mut reader = listening(&mut rt);
    resting(&mut rt, |rt| rt.update(submit));
    assert_eq!(focused(&rt), "speed/row/Apple(ring)");
    assert_eq!(read_out(&mut rt, &mut reader), ["Fill this in"]);
}

#[test]
fn a_group_the_submits_handler_brings_on_screen_takes_focus_and_its_error_is_announced() {
    let mut rt = run(App {
        speed_away: true,
        problems: vec![on_submit("speed")],
        ..app()
    });
    let mut reader = listening(&mut rt);
    rt.update(|s, tx| {
        s.speed_away = false;
        submit(s, tx);
    });
    for _ in 0..4 {
        rt.frame(FRAME);
    }
    assert_eq!(focused(&rt), "speed/row/Apple(ring)");
    assert_eq!(read_out(&mut rt, &mut reader), ["Fill this in"]);
}

#[test]
fn enter_in_a_sibling_keyed_under_the_field_in_error_announces_nothing() {
    let mut rt = with(&[on_submit("email")]);
    focus(&mut rt, "email/confirmation");
    let mut reader = listening(&mut rt);
    plain(&mut rt, Key::Enter);
    assert_eq!(focused(&rt), "email(ring)");
    assert_eq!(read_out(&mut rt, &mut reader), [""; 0]);
}

#[test]
fn enter_in_a_date_pickers_end_in_error_announces_it_and_from_its_start_moves_there() {
    for (from, announced) in [
        ("due/end-input", vec!["Fill this in"]),
        ("due/input", vec![]),
    ] {
        let mut rt = with(&[on_submit("due/end-input")]);
        focus(&mut rt, from);
        let mut reader = listening(&mut rt);
        plain(&mut rt, Key::Enter);
        assert_eq!(focused(&rt), "due/end-input(ring)");
        assert_eq!(read_out(&mut rt, &mut reader), announced, "from {from}");
    }
}

#[test]
fn a_refused_submit_scrolls_the_first_field_in_error_into_view() {
    let mut rt = run(App {
        scrolls: true,
        problems: vec![on_submit("code")],
        ..app()
    });
    let bottom = |rt: &Runtime<App>, key: &str| rect(rt, key)[1] + rect(rt, key)[3];
    assert!(rect(&rt, "code")[1] > bottom(&rt, "viewport"));
    rt.update(submit);
    rt.frame(FRAME);
    rt.frame(1.0);
    assert_eq!(focused(&rt), "code(ring)");
    assert!(bottom(&rt, "code") <= bottom(&rt, "viewport") + 1.0);
    assert!(rect(&rt, "code")[1] >= rect(&rt, "viewport")[1] - 1.0);
}

#[test]
fn enter_on_a_radio_of_the_group_in_error_announces_the_error() {
    let mut rt = with(&[on_submit("speed")]);
    focus(&mut rt, "speed");
    let mut reader = listening(&mut rt);
    plain(&mut rt, Key::Enter);
    assert_eq!(focused(&rt), "speed/row/Apple(ring)");
    assert_eq!(read_out(&mut rt, &mut reader), ["Fill this in"]);
}

#[test]
fn a_number_input_invalid_on_its_own_stays_invalid_in_a_field_with_no_problem() {
    let mut rt = with(&[]);
    focus(&mut rt, "quantity");
    typed(&mut rt, "999");
    assert!(is(&rt, "quantity", "invalid"), "past its range");
    assert_eq!(description(&rt, "quantity"), "Hint for Quantity");
}

#[test]
fn a_reset_hides_the_errors_that_wait_for_a_submit() {
    let mut rt = with(&[on_submit("email"), ("code", Problem::Now("Expired".into()))]);
    click(&mut rt, "save");
    assert!(is(&rt, "email", "invalid"));
    rt.update(|s, _| form().reset(s));
    rt.frame(FRAME);
    assert!(!is(&rt, "email", "invalid"));
    assert!(!has(&rt, "email/field-error"));
    assert!(is(&rt, "code", "invalid"));
}

#[test]
fn a_press_on_a_label_focuses_its_control_without_the_ring_and_opens_nothing() {
    let mut rt = with(&[]);
    for (control, lands_on) in [
        ("email", "email"),
        ("quantity", "quantity"),
        ("due/input", "due/input"),
        ("due/end-input", "due/end-input"),
        ("birthday", "birthday/month"),
        ("size", "size"),
        ("speed", "speed/row/Apple"),
        ("password", "password"),
        ("code", "code"),
    ] {
        click(&mut rt, &format!("{control}/field-label"));
        assert_eq!(focused(&rt), lands_on);
    }
    assert!(!has(&rt, "size-popup"));
    assert!(!has(&rt, "due-popup"));
    assert_eq!(rt.state.speed.checked(), None);
}

#[test]
fn a_label_is_no_tab_stop_under_web_focus() {
    let mut rt = run(App {
        web_focus: true,
        ..app()
    });
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "email(ring)");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "quantity(ring)");
}

#[test]
fn a_press_on_the_label_of_the_focused_number_input_commits_nothing() {
    let mut rt = with(&[]);
    focus(&mut rt, "quantity");
    typed(&mut rt, "7");
    click(&mut rt, "quantity/field-label");
    assert_eq!(focused(&rt), "quantity");
    assert_eq!(rt.state.commits, 0, "focus never left it");
}

#[test]
fn a_press_on_the_label_of_a_disabled_control_leaves_focus_where_it_is() {
    let mut rt = run(App {
        email_disabled: true,
        ..app()
    });
    focus(&mut rt, "quantity");
    click(&mut rt, "email/field-label");
    assert_eq!(focused(&rt), "quantity");
}
