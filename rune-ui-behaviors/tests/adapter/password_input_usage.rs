//! `PasswordInput` driven through Rune: where focus and the caret go, when the Caps Lock
//! warning shows, what a password manager is told, and that the password reaches nothing but
//! the app.

use crate::common;

use common::drive::{
    FRAME, caps_lock, click, focus, focused, has, listening, node, plain, read_out, space, states,
    typed,
};
use rune::accesskit::Action as Ak;
use rune::memo::MemoVerifyMode;
use rune::{Autofill, Cx, El, Env, Key, PhysicalInput, Runtime, SecretInput, Tx, col, memo, text};
use rune_ui_behaviors::{PasswordInput, PasswordInputState, PasswordKind, lens};

const PASSWORD: &str = "hunter2";
const FIELD: &str = "password";
const TOGGLE: &str = "password/toggle";
const WARNING: &str = "password/caps-lock";

#[derive(Default)]
struct App {
    password: PasswordInputState,
    changes: usize,
    submits: usize,
    /// What the app's own handlers on the field heard.
    heard: Vec<String>,
}

fn input() -> PasswordInput<App> {
    PasswordInput::new("password", lens!(App => password))
        .field(|_, field| {
            field
                .size(200.0, 32.0)
                .on_submit(|s: &mut App, _: &mut Tx| s.submits += 1)
                .on_focus_change(|s: &mut App, on, _: &mut Tx| s.heard.push(format!("focus:{on}")))
                .on_physical_input(|s: &mut App, input: &PhysicalInput, _: &mut Tx| {
                    if let PhysicalInput::Modifiers(_) = input {
                        s.heard.push("modifiers".into());
                    }
                    false
                })
                .on_input_change(|s: &mut App, _: &mut Tx| s.heard.push("change".into()))
        })
        .toggle("Show password", |_, _| text("Show").size(60.0, 24.0))
        .caps_lock("Caps Lock is on", |_| text("⇪ Caps Lock"))
        .on_change(|s: &mut App, _: &mut Tx| s.changes += 1)
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let parts = input().view(s, cx, "Password");
    col()
        .size(400.0, 200.0)
        .child(common::drive::button("before"))
        .child(parts.field)
        .child(parts.toggle)
        .children(parts.caps_lock)
}

fn runtime(app: App) -> Runtime<App> {
    let mut rt = Runtime::new(app, view, (400.0, 200.0), Env::default());
    rt.set_full_keyboard_access(true);
    rt.frame(0.0);
    rt.frame(FRAME);
    rt
}

/// The password in the field, with "nte" selected in the middle of it.
fn filled() -> Runtime<App> {
    let mut app = App::default();
    app.password.secret_mut().replace_str(PASSWORD);
    app.password.secret_mut().set_selection(2, 5);
    runtime(app)
}

fn secret(rt: &Runtime<App>) -> &SecretInput {
    rt.state.password.secret()
}

fn password(rt: &Runtime<App>) -> String {
    secret(rt).expose_secret(str::to_owned)
}

fn pressed(rt: &Runtime<App>) -> bool {
    let toggle = node(rt, TOGGLE);
    let states = states(&toggle);
    assert_ne!(states.contains(&"checked"), states.contains(&"unchecked"));
    states.contains(&"checked")
}

#[test]
fn typing_changes_the_password_and_tells_the_app() {
    let mut rt = runtime(App::default());
    focus(&mut rt, FIELD);
    typed(&mut rt, "h");
    typed(&mut rt, "i");
    plain(&mut rt, Key::Left);
    assert_eq!(password(&rt), "hi");
    assert_eq!(rt.state.changes, 2);
}

#[test]
fn a_pointers_press_on_the_toggle_keeps_the_fields_focus_caret_and_selection() {
    let mut rt = filled();
    focus(&mut rt, FIELD);
    for shown in [true, false, true] {
        click(&mut rt, TOGGLE);
        assert_eq!(secret(&rt).is_revealed(), shown);
        assert_eq!(pressed(&rt), shown);
        assert_eq!(focused(&rt), "password");
        assert_eq!(secret(&rt).selection_range(), (2, 5));
    }
    assert_eq!(rt.state.heard, ["focus:true"], "focus never left");
    typed(&mut rt, "N");
    assert_eq!(password(&rt), "huNr2", "typing goes on over the selection");
}

#[test]
fn a_pointers_press_on_the_toggle_from_elsewhere_goes_back_to_the_caret() {
    let mut rt = filled();
    focus(&mut rt, FIELD);
    for from in ["before", TOGGLE] {
        let from: &'static str = from;
        focus(&mut rt, from);
        click(&mut rt, TOGGLE);
        assert_eq!(focused(&rt), "password", "from {from}, without the ring");
        assert_eq!(secret(&rt).selection_range(), (2, 5), "from {from}");
    }
}

#[test]
fn keys_and_a_screen_readers_click_leave_focus_where_it_is() {
    let mut rt = filled();
    focus(&mut rt, FIELD);
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "password/toggle(ring)");
    space(&mut rt);
    assert!(pressed(&rt));
    plain(&mut rt, Key::Enter);
    assert!(!pressed(&rt));
    assert_eq!(focused(&rt), "password/toggle(ring)");

    focus(&mut rt, "before");
    assert!(rt.accessibility_action(TOGGLE, Ak::Click, None));
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert!(pressed(&rt));
    assert_eq!(focused(&rt), "before(ring)");
}

#[test]
fn enter_in_the_field_submits_and_never_presses_the_toggle() {
    let mut rt = filled();
    focus(&mut rt, FIELD);
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.submits, 1);
    assert!(!secret(&rt).is_revealed());
}

#[test]
fn caps_lock_pressed_alone_shows_the_warning_and_takes_it_away() {
    let mut rt = runtime(App::default());
    focus(&mut rt, FIELD);
    assert!(!has(&rt, WARNING));
    caps_lock(&mut rt, true);
    let warning = node(&rt, WARNING);
    assert_eq!(warning["role"], "status");
    assert_eq!(
        warning["name"], "Caps Lock is on",
        "the words, not the look"
    );
    assert!(states(&warning).contains(&"live-polite"));
    caps_lock(&mut rt, false);
    assert!(!has(&rt, WARNING));
}

#[test]
fn the_warning_shows_only_while_the_field_has_focus() {
    let mut rt = runtime(App::default());
    caps_lock(&mut rt, true);
    assert!(!has(&rt, WARNING), "nothing has focus");
    focus(&mut rt, FIELD);
    assert!(has(&rt, WARNING), "Caps Lock was on before focus came");
    focus(&mut rt, TOGGLE);
    assert!(!has(&rt, WARNING), "the toggle has focus");
    click(&mut rt, FIELD);
    assert!(has(&rt, WARNING), "a press brought focus back");
}

#[test]
fn the_warning_goes_as_the_window_goes_inactive_and_comes_back_at_the_next_key() {
    let mut rt = runtime(App::default());
    rt.window_focus(true);
    focus(&mut rt, FIELD);
    caps_lock(&mut rt, true);
    assert!(has(&rt, WARNING));
    rt.window_focus(false);
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert!(!has(&rt, WARNING), "no modifiers input came");
    rt.window_focus(true);
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert!(!has(&rt, WARNING));
    caps_lock(&mut rt, true);
    assert!(has(&rt, WARNING));
}

#[test]
fn a_read_only_password_can_be_shown_and_not_changed() {
    let mut rt = filled();
    rt.update(|s, _| input().set_read_only(s, true));
    rt.frame(FRAME);
    assert!(states(&node(&rt, FIELD)).contains(&"read-only"));
    focus(&mut rt, FIELD);
    click(&mut rt, TOGGLE);
    assert!(pressed(&rt));
    typed(&mut rt, "x");
    assert_eq!(password(&rt), PASSWORD);
    assert_eq!(rt.state.changes, 0);
}

#[test]
fn a_disabled_password_input_takes_no_focus_and_no_press() {
    let mut rt = filled();
    focus(&mut rt, FIELD);
    caps_lock(&mut rt, true);
    assert!(has(&rt, WARNING));
    rt.update(|s, _| input().set_disabled(s, true));
    rt.frame(FRAME);
    rt.frame(FRAME);
    for part in [FIELD, TOGGLE] {
        assert!(states(&node(&rt, part)).contains(&"disabled"), "{part}");
        click(&mut rt, part);
        assert_eq!(focused(&rt), "");
    }
    assert!(!secret(&rt).is_revealed());
    assert!(!has(&rt, WARNING));

    rt.update(|s, _| input().set_disabled(s, false));
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert!(!has(&rt, WARNING), "the warning waits for focus");
}

#[test]
fn hide_hides_the_password_and_keeps_it() {
    let mut rt = filled();
    click(&mut rt, TOGGLE);
    assert!(pressed(&rt));
    rt.update(|s, _| input().hide(s));
    rt.frame(FRAME);
    assert!(!pressed(&rt));
    assert_eq!(password(&rt), PASSWORD);
}

#[test]
fn the_apps_own_handlers_on_the_field_still_run() {
    let mut rt = runtime(App::default());
    focus(&mut rt, FIELD);
    caps_lock(&mut rt, true);
    typed(&mut rt, "x");
    focus(&mut rt, "before");
    let heard = ["focus:true", "modifiers", "change", "focus:false"];
    assert_eq!(rt.state.heard, heard);
    assert_eq!(rt.state.changes, 1);
}

/// Rune compares a memo's fresh field with the cached one, autofill hint included, and says
/// where they differ.
#[test]
fn a_password_manager_is_told_a_current_or_a_new_password() {
    struct Form {
        password: PasswordInputState,
        kind: PasswordKind,
        hint: Option<Autofill>,
    }
    fn view(s: &Form, cx: &mut Cx<Form>) -> El {
        let input = PasswordInput::new("password", lens!(Form => password)).kind(s.kind);
        memo("field", 0, || {
            let field = input.view(s, cx, "Password").field;
            match s.hint {
                Some(hint) => field.autofill(hint),
                None => field,
            }
        })
    }
    let told = |kind, hint| {
        let form = Form {
            password: PasswordInputState::new(),
            kind,
            hint: None,
        };
        let mut rt = Runtime::new(form, view, (400.0, 200.0), Env::default());
        rt.verify_memos(MemoVerifyMode::WARN);
        rt.frame(0.0);
        rt.update(move |s, _| s.hint = Some(hint));
        rt.frame(FRAME);
        rt.stale_memo_reuses().is_empty()
    };
    use Autofill::{CurrentPassword, NewPassword};
    assert!(told(PasswordKind::Current, CurrentPassword));
    assert!(!told(PasswordKind::Current, NewPassword));
    assert!(told(PasswordKind::New, NewPassword));
    assert!(!told(PasswordKind::New, CurrentPassword));
    assert_eq!(PasswordKind::default(), PasswordKind::Current);
}

/// Everything Rune and the adapter say of the window, hidden and shown.
#[test]
fn the_password_reaches_no_debug_output_tree_or_announcement() {
    let mut rt = runtime(App::default());
    let mut reader = listening(&mut rt);
    focus(&mut rt, FIELD);
    caps_lock(&mut rt, true);
    for c in PASSWORD.chars() {
        typed(&mut rt, &c.to_string());
    }
    for shown in [false, true] {
        assert_eq!(secret(&rt).is_revealed(), shown);
        assert_eq!(password(&rt), PASSWORD);
        let said = [
            ("the state", format!("{:?}", rt.state.password)),
            ("the tree", rt.accessibility_json().to_string()),
            ("the tree's nodes", format!("{:?}", rt.accessibility_tree())),
            ("the web's tree", rt.a11y_json()),
            ("the elements", format!("{:?}", rt.elements())),
            ("the announcer", read_out(&mut rt, &mut reader).join("\n")),
        ];
        for (from, words) in said {
            assert!(!words.contains(PASSWORD), "{from}, shown: {shown}: {words}");
        }
        click(&mut rt, TOGGLE);
    }
}
