//! With Rune core alone: a modal on the Playground stage keeps Tab inside itself, as it does in a
//! plain runtime, though the Playground lays its side column out after the stage. Before Rune
//! fixed anomalyco/rune#1372, a modal's trap held every element after it in tree order, so Tab
//! from the modal's last control went to the side column. Pinned, so a Rune that lets the trap
//! leak again shows up as a failure here.

use rune::{App, AppSpec, Cx, El, Env, Key, KeyEvent, Mods, Playground, Runtime, Story, col, el};

struct Root;
struct Modal;

fn root_view(_: &Root, _: &mut Cx<Root>) -> El {
    el()
}

fn button(key: &str) -> El {
    el().key(key)
        .role("button")
        .label(key)
        .focusable(true)
        .size(80.0, 24.0)
}

fn view(_: &Modal, _: &mut Cx<Modal>) -> El {
    col().child(button("page")).child(
        col()
            .key("modal")
            .modal(false, |_: &mut Modal| {})
            .child(button("first"))
            .child(button("last")),
    )
}

fn focused<S: 'static>(rt: &Runtime<S>) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key)
}

fn tab_from_last<S: 'static>(rt: &mut Runtime<S>) -> Option<String> {
    rt.set_full_keyboard_access(true);
    rt.update(|_, tx| tx.focus("last", true));
    rt.frame(1.0 / 60.0);
    assert_eq!(focused(rt).as_deref(), Some("last"));
    rt.key(KeyEvent {
        key: Key::Tab,
        mods: Mods::default(),
    });
    rt.frame(1.0 / 60.0);
    rt.frame(1.0 / 60.0);
    focused(rt)
}

#[test]
fn in_a_plain_runtime_tab_wraps_inside_the_modal() {
    let mut rt = Runtime::new(Modal, view, (600.0, 400.0), Env::default());
    rt.frame(0.0);
    assert_eq!(tab_from_last(&mut rt).as_deref(), Some("first"));
}

#[test]
fn on_the_playground_stage_tab_wraps_inside_the_modal_too() {
    let spec = AppSpec::new("repro", (900.0, 600.0), || Root, root_view);
    let playground = Playground::<Root>::new()
        .story(Story::new("Repro/Modal", || Modal, view).variant("Only", |_| {}));
    let mut rt = App::new(spec)
        .playground(playground)
        .headless_runtime((900.0, 600.0), Env::new(false, 1.0));
    rt.frame(0.0);
    rt.open_playground("Repro/Modal", None);
    assert_eq!(tab_from_last(&mut rt).as_deref(), Some("first"));
}
