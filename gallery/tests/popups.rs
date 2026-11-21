//! Popups on the Playground's stage, where `Layer::mount` sits inside the stage rather than at
//! the window's root: each opens beside its trigger inside the stage, takes focus, and Escape
//! closes it and gives focus back without the Playground taking the key.

use gallery::script;
use rune::{App, ElementInfo, Env, Runtime};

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

/// Runs the replay on to a little after step `i`'s key.
fn after_step(rt: &mut Runtime<gallery::Root>, ran: &mut f64, steps: &[script::Step], i: usize) {
    let until = script::times(steps)[i] + 0.3;
    while *ran < until {
        rt.frame(FRAME);
        *ran += FRAME;
    }
}

fn focused(rt: &Runtime<gallery::Root>) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key)
}

fn the_stage(rt: &Runtime<gallery::Root>) -> ElementInfo {
    rt.elements()
        .into_iter()
        .find(|e| {
            e.key.as_deref().is_some_and(|k| {
                k.strip_prefix("playground-stage-")
                    .is_some_and(|n| n.parse::<u32>().is_ok())
            })
        })
        .expect("the stage")
}

fn inside(inner: [f32; 4], outer: [f32; 4]) -> bool {
    inner[0] >= outer[0] - 0.5
        && inner[1] >= outer[1] - 0.5
        && inner[0] + inner[2] <= outer[0] + outer[2] + 0.5
        && inner[1] + inner[3] <= outer[1] + outer[3] + 0.5
}

#[test]
fn a_select_opens_under_its_trigger_and_escape_gives_focus_back_on_the_stage() {
    let entry = gallery::stories::all()
        .into_iter()
        .find(|e| e.path() == "Inputs/Select")
        .expect("the story");
    let steps = entry.script(0);
    let mut rt = stage(entry.path());
    let mut ran = 0.0;

    after_step(&mut rt, &mut ran, steps, 1);
    let trigger = rt.playground_element("coffee").expect("the trigger").rect;
    let list = rt
        .playground_element("coffee-popup")
        .expect("Enter opened the list on the stage")
        .rect;
    assert!(
        list[1] >= trigger[1] + trigger[3] - 0.5,
        "the list opens under its trigger: {list:?} under {trigger:?}"
    );
    assert!(
        (list[0] - trigger[0]).abs() < 1.0,
        "the list lines up with its trigger: {list:?} and {trigger:?}"
    );
    assert!(
        inside(list, the_stage(&rt).rect),
        "the list is inside the stage"
    );
    assert_eq!(
        focused(&rt).as_deref(),
        Some("coffee/row/Latte"),
        "focus moved into the list, on the value"
    );

    let escape = steps
        .iter()
        .position(|s| s.press == script::Press::Escape)
        .expect("the script presses Escape");
    after_step(&mut rt, &mut ran, steps, escape - 1);
    assert!(
        rt.playground_element("coffee-popup").is_some(),
        "open again before Escape"
    );
    after_step(&mut rt, &mut ran, steps, escape);
    assert!(
        rt.playground_element("coffee-popup").is_none(),
        "Escape closed the list"
    );
    assert_eq!(
        focused(&rt).as_deref(),
        Some("coffee"),
        "focus went back to the trigger"
    );
    assert!(
        rt.playground_element("coffee").is_some(),
        "the Playground is still open on the story: Escape was the popup's"
    );
}
