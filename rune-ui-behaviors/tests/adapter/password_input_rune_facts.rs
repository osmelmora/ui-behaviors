//! The Rune `0424025` behavior `PasswordInput` relies on: where a press on a button puts focus
//! and what it says of itself, what keeps a masked field's caret, who hears Caps Lock and which
//! input is drawn for it, and what a shown password's node says.

use crate::common;

use common::drive::{FRAME, caps_lock, click, focus, focused, node, plain, space};
use rune::accesskit::Action as Ak;
use rune::{
    Cx, El, Env, Key, KeyEvent, Mods, PhysicalInput, PhysicalKeyCode, Runtime, SecretInput,
    TextStyle, Tx, col, el, secret_input, text,
};

const PASSWORD: &str = "hunter2";

#[derive(Default)]
struct S {
    secret: SecretInput,
    /// The button keeps the field's focus on a press.
    preserve: bool,
    /// Return presses the focused button.
    returns: bool,
    disabled: bool,
    read_only: bool,
    /// The physical input handler takes a change of modifiers.
    take: bool,
    caps_lock: bool,
    log: Vec<String>,
}

fn caps(s: &mut S, heard: &str, tx: &Tx) {
    s.caps_lock = tx.key_modifier_state().caps_lock();
    s.log.push(format!("{heard}:{}", s.caps_lock));
}

fn view(s: &S, _: &mut Cx<S>) -> El {
    let field = secret_input(&s.secret, TextStyle::new(14.0, 400.0))
        .key("field")
        .label("Password")
        .size(200.0, 32.0)
        .read_only(s.read_only)
        .on_secret_edit(|s: &mut S| &mut s.secret)
        .on_submit(|s: &mut S, _: &mut Tx| s.log.push("submit".to_owned()))
        .on_physical_input(|s: &mut S, input: &PhysicalInput, tx: &mut Tx| {
            let heard = match input {
                PhysicalInput::Modifiers(_) => "modifiers",
                PhysicalInput::Key { .. } => "key",
                PhysicalInput::FocusLost => return false,
            };
            caps(s, heard, tx);
            s.take && heard == "modifiers"
        })
        .on_focus_change(|s: &mut S, focused, tx: &mut Tx| {
            if focused {
                caps(s, "focus", tx);
            }
        });
    let button = el()
        .key("button")
        .role("button")
        .label("Show password")
        .size(80.0, 24.0)
        .focusable(true)
        .preserve_focus_on_press(s.preserve)
        .disabled(s.disabled)
        .on_press(|s: &mut S, tx: &mut Tx| {
            let point = tx.press_point().is_some();
            s.log.push(format!("press:{point}"));
        });
    let button = match s.returns {
        true => button.press_on_return(),
        false => button,
    };
    col()
        .size(300.0, 200.0)
        .child(field)
        .child(button)
        .child(text(s.caps_lock.to_string()).key("drawn"))
}

fn runtime(s: S) -> Runtime<S> {
    let mut rt = Runtime::new(s, view, (300.0, 200.0), Env::default());
    rt.frame(0.0);
    rt.frame(FRAME);
    rt
}

fn with_password() -> S {
    let mut secret = SecretInput::new(PASSWORD.to_owned());
    secret.set_selection(2, 5);
    S {
        secret,
        ..S::default()
    }
}

fn drawn(rt: &Runtime<S>) -> String {
    node(rt, "drawn")["name"].as_str().unwrap().to_owned()
}

fn log(rt: &mut Runtime<S>) -> Vec<String> {
    std::mem::take(&mut rt.state.log)
}

#[test]
fn f1_a_press_on_a_focusable_button_leaves_the_field_focused_only_when_asked_to() {
    let mut rt = runtime(S {
        preserve: true,
        ..with_password()
    });
    focus(&mut rt, "field");
    assert_eq!(focused(&rt), "field(ring)");
    click(&mut rt, "button");
    assert_eq!(focused(&rt), "field", "a press takes the ring only");
    assert_eq!(rt.state.secret.selection_range(), (2, 5));

    let mut rt = runtime(with_password());
    focus(&mut rt, "field");
    click(&mut rt, "button");
    assert_ne!(focused(&rt), "field");
}

#[test]
fn f2_only_a_pointers_press_has_a_point() {
    let mut rt = runtime(S {
        returns: true,
        ..S::default()
    });
    click(&mut rt, "button");
    assert_eq!(log(&mut rt), ["press:true"]);
    focus(&mut rt, "button");
    space(&mut rt);
    plain(&mut rt, Key::Enter);
    assert!(rt.accessibility_action("button", Ak::Click, None));
    rt.frame(FRAME);
    assert_eq!(log(&mut rt), ["press:false", "press:false", "press:false"]);
}

#[test]
fn f3_showing_hiding_and_focusing_again_keep_the_caret_and_the_selection() {
    let mut rt = runtime(with_password());
    focus(&mut rt, "field");
    for shown in [true, false] {
        rt.update(move |s, _| s.secret.set_revealed(shown));
        rt.frame(FRAME);
        assert_eq!(rt.state.secret.selection_range(), (2, 5), "shown: {shown}");
    }
    focus(&mut rt, "button");
    rt.update(|_, tx| tx.focus("field", false));
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(focused(&rt), "field");
    assert_eq!(rt.state.secret.selection_range(), (2, 5));
}

#[test]
fn f4_the_focused_field_hears_caps_lock_pressed_alone_and_only_a_taken_change_is_drawn() {
    let mut rt = runtime(S {
        take: true,
        ..S::default()
    });
    caps_lock(&mut rt, true);
    assert!(log(&mut rt).is_empty(), "nothing has focus");
    focus(&mut rt, "field");
    assert_eq!(log(&mut rt), ["focus:true"]);
    assert_eq!(drawn(&rt), "true");
    caps_lock(&mut rt, false);
    assert_eq!(log(&mut rt), ["modifiers:false"]);
    assert_eq!(drawn(&rt), "false");

    rt.state.take = false;
    caps_lock(&mut rt, true);
    assert_eq!(log(&mut rt), ["modifiers:true"]);
    assert_eq!(drawn(&rt), "false", "heard and not drawn");
}

#[test]
fn f5_a_key_tells_the_field_caps_lock_and_goes_on_to_the_editor() {
    let mut rt = runtime(S::default());
    focus(&mut rt, "field");
    log(&mut rt);
    rt.set_key_modifier_state(rt.key_modifier_state().with_caps_lock(true));
    rt.physical_key_input(
        PhysicalInput::Key {
            key: PhysicalKeyCode::KeyA,
            mods: Mods::default(),
            pressed: true,
            repeat: false,
            text: None,
            consumed_mods: Mods::default(),
        },
        KeyEvent {
            key: Key::Text("A".into()),
            mods: Mods::default(),
        },
        None,
    );
    rt.frame(FRAME);
    assert_eq!(log(&mut rt), ["key:true"]);
    assert_eq!(drawn(&rt), "true");
    rt.state.secret.expose_secret(|text| assert_eq!(text, "A"));
}

#[test]
fn f6_a_shown_password_stays_a_password_field_without_a_value() {
    let mut rt = runtime(with_password());
    for shown in [false, true] {
        rt.update(move |s, _| s.secret.set_revealed(shown));
        rt.frame(FRAME);
        let field = node(&rt, "field");
        assert_eq!(field["role"], "password-input", "shown: {shown}");
        assert!(field.get("value").is_none(), "shown: {shown}, {field}");
        assert!(!rt.accessibility_json().to_string().contains(PASSWORD));
    }
}

#[test]
fn f7_return_presses_a_focused_button_only_when_asked_to() {
    for returns in [false, true] {
        let mut rt = runtime(S {
            returns,
            ..S::default()
        });
        focus(&mut rt, "button");
        plain(&mut rt, Key::Enter);
        assert_eq!(log(&mut rt).len(), usize::from(returns), "{returns}");
    }
}

#[test]
fn f8_a_disabled_button_still_runs_its_press_handler() {
    let mut rt = runtime(S {
        disabled: true,
        ..S::default()
    });
    click(&mut rt, "button");
    assert_eq!(log(&mut rt), ["press:true"]);
}

#[test]
fn f9_return_in_a_read_only_field_submits_nothing() {
    for read_only in [false, true] {
        let mut rt = runtime(S {
            read_only,
            ..with_password()
        });
        focus(&mut rt, "field");
        log(&mut rt);
        plain(&mut rt, Key::Enter);
        assert_eq!(log(&mut rt).len(), usize::from(!read_only), "{read_only}");
    }
}
