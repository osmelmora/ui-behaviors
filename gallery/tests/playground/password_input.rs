//! The Password input story on the Playground's stage: a password shown and left there hides as
//! the window goes inactive or the page is hidden, as `PasswordInput::hide` asks of an app, and
//! stays hidden as either comes back. Rune tells the window's root of the first, and wakes the
//! story's poll for the second; on the stage both are the story's.

use gallery::script;
use rune::rune_json::Value;
use rune::{App, Env, Runtime};

const FRAME: f64 = 1.0 / 60.0;

fn stage(path: &str) -> Runtime<gallery::Root> {
    let mut rt = App::new(gallery::spec())
        .playground(gallery::playground())
        .headless_runtime((1240.0, 780.0), Env::new(false, 1.0));
    rt.frame(0.0);
    rt.open_playground(path, None);
    rt.playground_trigger('r');
    rt
}

/// Runs the replay on to `until` seconds.
fn run_to(rt: &mut Runtime<gallery::Root>, ran: &mut f64, until: f64) {
    while *ran < until {
        rt.frame(FRAME);
        *ran += FRAME;
    }
}

/// The step labelled `label` in `steps`.
fn step(steps: &[script::Step], label: &str) -> usize {
    steps
        .iter()
        .position(|s| s.label == label)
        .unwrap_or_else(|| panic!("the script has no step \"{label}\""))
}

/// Whether the button reads pressed, as a screen reader hears it.
fn pressed(rt: &Runtime<gallery::Root>) -> bool {
    fn find<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
        if v["key"] == key {
            return Some(v);
        }
        v["children"].as_array()?.iter().find_map(|c| find(c, key))
    }
    let tree = rt.accessibility_json();
    let toggle = find(&tree, "password/toggle").expect("the button");
    let states = toggle["states"].as_array();
    states.is_some_and(|states| states.iter().any(|s| s == "checked"))
}

/// How far across the window the focused field's caret sits, after the last character it
/// draws: further for the shown letters than for the dots, or the other way.
fn caret_x(rt: &Runtime<gallery::Root>) -> f32 {
    let field = rt.playground_element("password").expect("the field");
    field.caret.expect("the field has focus")[0]
}

/// The story's script played on the stage until the password is shown, with focus back in the
/// field: the runtime, how long it ran, when the step that went back ran, and where the caret
/// sat after the dots before the password was shown.
fn shown() -> (Runtime<gallery::Root>, f64, f64, f32) {
    let entry = gallery::stories::all()
        .into_iter()
        .find(|e| e.path() == "Inputs/Password input")
        .expect("the story");
    let steps = entry.script(0);
    let times = script::times(steps);
    let mut rt = stage(entry.path());
    let mut ran = 0.0;

    let typed = step(steps, "Tab to the button") - 1;
    run_to(&mut rt, &mut ran, times[typed] + 0.3);
    assert!(!pressed(&rt), "hidden as it was typed");
    let dots = caret_x(&rt);

    let back = times[step(steps, "Shift+Tab back to the field")];
    run_to(&mut rt, &mut ran, back + 0.3);
    assert!(pressed(&rt), "shown, with focus back in the field");
    let letters = caret_x(&rt);
    assert!(
        (letters - dots).abs() > 1.0,
        "the shown letters end elsewhere than the dots: {letters} and {dots}"
    );
    (rt, ran, back, dots)
}

#[test]
fn a_shown_password_hides_as_the_window_goes_inactive_and_stays_hidden_as_it_comes_back() {
    let (mut rt, mut ran, back, dots) = shown();

    // Each change of the window settles in a tenth of a second, before the script's next key.
    rt.window_focus(false);
    run_to(&mut rt, &mut ran, back + 0.4);
    assert!(
        !pressed(&rt),
        "the button no longer reads pressed once the window is inactive"
    );
    let inactive = caret_x(&rt);
    assert!(
        (inactive - dots).abs() < 0.5,
        "the field draws dots again once the window is inactive: its caret at {inactive}, \
         after the dots at {dots}"
    );

    rt.window_focus(true);
    run_to(&mut rt, &mut ran, back + 0.5);
    assert!(
        !pressed(&rt),
        "coming back to the window doesn't show the password"
    );
    let active = caret_x(&rt);
    assert!(
        (active - dots).abs() < 0.5,
        "the field still draws dots as the window comes back: its caret at {active}"
    );
}

/// A browser's Back hides the page and can leave the window active: no `window_focus` call.
#[test]
fn a_shown_password_is_hidden_when_a_hidden_page_comes_back() {
    let (mut rt, mut ran, back, dots) = shown();

    rt.set_live_visible(false);
    run_to(&mut rt, &mut ran, back + 0.4);
    rt.set_live_visible(true);
    run_to(&mut rt, &mut ran, back + 0.5);
    assert!(
        !pressed(&rt),
        "the button no longer reads pressed as the page comes back"
    );
    let caret = caret_x(&rt);
    assert!(
        (caret - dots).abs() < 0.5,
        "the field draws dots as the page comes back: its caret at {caret}, after the dots at \
         {dots}"
    );
}
