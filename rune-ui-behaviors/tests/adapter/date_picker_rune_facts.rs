//! What Rune at 4013600 does with the elements a date picker builds: a single-line text field
//! inside [`Layer::field`] with a key handler chained after the layer's, a trigger beside it,
//! and a form's default button. Each test is one fact the DatePicker adapter rests on.

use crate::common;

use common::drive::{FRAME, click, focus, focused, plain, typed};
use rune::{
    Cx, El, Env, Key, KeyEvent, Mods, Runtime, TextEdit, TextStyle, Tx, col, el, text_input,
};
use rune_ui_behaviors::{Layer, Window, window};
use ui_behaviors::Overlays;

const WINDOW: Window<Rig> = window!(Rig => overlays);

#[derive(Default)]
struct Rig {
    overlays: Overlays,
    edit: TextEdit,
    /// The chained key handler takes Enter.
    takes_enter: bool,
    /// The editor's accessor writes this text, as a sync there would.
    sync_to: Option<String>,
    log: Vec<String>,
}

fn view(s: &Rig, _: &mut Cx<Rig>) -> El {
    let layer = Layer::new(WINDOW, s);
    let field = text_input(&s.edit, TextStyle::new(14.0, 400.0))
        .key("field")
        .size(160.0, 24.0)
        .single_line()
        .on_edit(|s: &mut Rig| {
            s.log.push("edit".to_owned());
            if let Some(text) = &s.sync_to {
                let text = text.clone();
                s.edit.replace_text(text);
            }
            &mut s.edit
        })
        .on_input_change(|s: &mut Rig, _: &mut Tx| {
            let text = s.edit.text.clone();
            s.log.push(format!("change {text}"));
        });
    let field = layer
        .field(field)
        .chain_on_input_key(|s: &mut Rig, ev: &KeyEvent, _: &mut Tx| {
            let alt = if ev.mods.alt { " alt" } else { "" };
            s.log.push(format!("key {:?}{alt}", ev.key));
            ev.key == Key::Enter && s.takes_enter
        })
        .chain_on_focus_change(|s: &mut Rig, focused, _: &mut Tx| {
            if !focused {
                s.log.push("blur".to_owned());
            }
        });
    let trigger = el()
        .key("trigger")
        .role("button")
        .label("Choose date")
        .size(80.0, 24.0)
        .focusable(true)
        .on_press(|s: &mut Rig| s.log.push("press trigger".to_owned()));
    let submit = el()
        .key("submit")
        .role("button")
        .label("Submit")
        .size(80.0, 24.0)
        .default_button()
        .on_press(|s: &mut Rig| s.log.push("default".to_owned()));
    let page = col().child(field).child(trigger).child(submit);
    layer
        .mount(page)
        .unwrap_or_else(|_| el().key("mount-error"))
}

fn rig(setup: impl FnOnce(&mut Rig)) -> Runtime<Rig> {
    let mut s = Rig::default();
    setup(&mut s);
    let mut rt = Runtime::new(s, view, (480.0, 240.0), Env::default());
    rt.poll = Some(|s: &mut Rig, now, tx| WINDOW.poll(s, now, tx));
    rt.set_full_keyboard_access(true);
    rt.frame(0.0);
    rt.frame(FRAME);
    focus(&mut rt, "field");
    rt.state.log.clear();
    rt
}

fn log(rt: &mut Runtime<Rig>) -> Vec<String> {
    std::mem::take(&mut rt.state.log)
        .into_iter()
        .filter(|line| line != "edit")
        .collect()
}

#[test]
fn f11_alt_down_in_a_single_line_field_reaches_a_handler_chained_after_layer_field() {
    let mut rt = rig(|_| {});
    let alt = Mods {
        alt: true,
        ..Mods::default()
    };
    common::drive::key(&mut rt, Key::Down, alt);
    assert_eq!(log(&mut rt), ["key Down alt"]);
    assert_eq!(focused(&rt), "field(ring)");
}

#[test]
fn f12_enter_in_a_field_reaches_the_chained_handler_before_the_default_button() {
    let mut rt = rig(|_| {});
    plain(&mut rt, Key::Enter);
    assert_eq!(log(&mut rt), ["key Enter", "default"]);

    let mut rt = rig(|s| s.takes_enter = true);
    plain(&mut rt, Key::Enter);
    assert_eq!(
        log(&mut rt),
        ["key Enter"],
        "a handler that takes Enter stops the default button"
    );
}

#[test]
fn f13_the_fields_blur_runs_before_a_press_on_the_trigger_and_on_tab() {
    let mut rt = rig(|_| {});
    typed(&mut rt, "2026");
    let _ = log(&mut rt);
    click(&mut rt, "trigger");
    assert_eq!(log(&mut rt), ["blur", "press trigger"]);

    let mut rt = rig(|_| {});
    plain(&mut rt, Key::Tab);
    let mut heard = log(&mut rt);
    heard.retain(|line| !line.starts_with("key"));
    assert_eq!(heard, ["blur"]);
    assert_eq!(focused(&rt), "trigger(ring)");
}

#[test]
fn f14_an_edit_reads_the_editor_more_than_once_so_an_accessor_that_writes_it_undoes_the_edit() {
    let mut rt = rig(|_| {});
    rt.state.log.clear();
    typed(&mut rt, "2026");
    let edits = rt.state.log.iter().filter(|line| *line == "edit").count();
    assert!(edits > 1, "{:?}", rt.state.log);
    assert_eq!(rt.state.edit.text, "2026");
    assert_eq!(log(&mut rt), ["key Text(\"2026\")", "change 2026"]);

    let mut rt = rig(|s| s.sync_to = Some(String::new()));
    typed(&mut rt, "2026");
    assert_eq!(rt.state.edit.text, "");
    assert_eq!(
        log(&mut rt),
        ["key Text(\"2026\")", "change "],
        "the change is heard with the text as it was"
    );
}
