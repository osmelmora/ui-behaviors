//! When a form's problems show, which field a refused submit goes to, and which errors are
//! announced, by vercel's `field.test.ts` and its form specs.

use ui_behaviors::form::{Form, Problem, Submit};

fn now(words: &str) -> Option<Problem> {
    Some(Problem::Now(words.into()))
}

fn on_submit(words: &str) -> Option<Problem> {
    Some(Problem::OnSubmit(words.into()))
}

fn submit(
    form: &mut Form<&'static str>,
    fields: &[(&'static str, Option<Problem>)],
) -> Submit<&'static str> {
    form.submit(fields.iter().map(|(key, problem)| (*key, problem.as_ref())))
}

#[test]
fn a_problem_that_waits_shows_once_a_submit_is_refused_and_one_for_now_shows_at_once() {
    let mut form = Form::new();
    let (empty, taken) = (on_submit("Enter a name."), now("That name is taken."));
    assert_eq!(form.shown(None), None);
    assert_eq!(form.shown(empty.as_ref()), None);
    assert_eq!(form.shown(taken.as_ref()), Some("That name is taken."));

    let refused = submit(&mut form, &[("name", empty.clone())]);
    assert_eq!(refused, Submit::Refused { focus: "name" });
    assert_eq!(form.shown(empty.as_ref()), Some("Enter a name."));
    assert_eq!(form.shown(None), None);
}

#[test]
fn a_refused_submit_goes_to_the_first_field_in_error_whichever_kind_it_is() {
    let mut form = Form::new();
    let fields = [
        ("email", None),
        ("name", on_submit("Enter a name.")),
        ("age", now("Enter a number.")),
    ];
    assert_eq!(
        submit(&mut form, &fields),
        Submit::Refused { focus: "name" }
    );
    let fields = [("email", None), ("name", None), fields[2].clone()];
    assert_eq!(submit(&mut form, &fields), Submit::Refused { focus: "age" });
}

#[test]
fn an_accepted_submit_reveals_nothing() {
    let mut form = Form::new();
    let right = [("name", None), ("email", None)];
    assert_eq!(submit(&mut form, &right), Submit::Accepted);
    assert_eq!(form.shown(on_submit("Enter a name.").as_ref()), None);
}

#[test]
fn a_refused_submit_reveals_a_field_that_was_right_and_is_emptied_later() {
    let mut form = Form::new();
    let _ = submit(
        &mut form,
        &[("name", None), ("email", on_submit("Enter an email."))],
    );
    let emptied = on_submit("Enter a name.");
    assert_eq!(form.shown(emptied.as_ref()), Some("Enter a name."));
    // Fixing everything and submitting leaves a later mistake showing at once.
    assert_eq!(submit(&mut form, &[("name", None)]), Submit::Accepted);
    assert_eq!(form.shown(emptied.as_ref()), Some("Enter a name."));
}

#[test]
fn a_reset_hides_what_waits_for_a_submit_again() {
    let mut form = Form::new();
    let (empty, taken) = (on_submit("Enter a name."), now("That name is taken."));
    let _ = submit(&mut form, &[("name", empty.clone())]);
    form.reset();
    assert_eq!(form.shown(empty.as_ref()), None);
    assert_eq!(form.shown(taken.as_ref()), Some("That name is taken."));
    assert!(!form.is_quiet(&"name", "Enter a name."));
}

#[test]
fn only_the_words_the_last_submit_found_on_that_field_are_quiet() {
    let mut form = Form::new();
    assert!(
        !form.is_quiet(&"name", "Enter a name."),
        "an error that shows before any submit is announced"
    );
    let _ = submit(
        &mut form,
        &[
            ("name", on_submit("Enter a name.")),
            ("email", on_submit("Enter an email.")),
        ],
    );
    assert!(form.is_quiet(&"name", "Enter a name."));
    assert!(form.is_quiet(&"email", "Enter an email."));
    assert!(!form.is_quiet(&"name", "Use letters only."));
    assert!(!form.is_quiet(&"email", "Enter a name."));

    // The next submit finds other words: the old ones are news again.
    let _ = submit(&mut form, &[("name", now("That name is taken."))]);
    assert!(form.is_quiet(&"name", "That name is taken."));
    assert!(!form.is_quiet(&"name", "Enter a name."));
    let _ = submit(&mut form, &[("name", None)]);
    assert!(!form.is_quiet(&"name", "That name is taken."));
}
