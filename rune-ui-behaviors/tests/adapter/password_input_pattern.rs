use rune::{Cx, El, Env, LiveRegion, Runtime, Tx, col, el, text};
use rune_ui_behaviors::testing::{PasswordInputPattern, Pattern, PatternError, check_pattern};
use rune_ui_behaviors::{PasswordInput, PasswordInputState, lens};

const PASSWORD: &str = "hunter2";
const WARNING: &str = "Caps Lock is on";
/// What the checker says of the button's state after each step.
const PRESSED: &str = "the button reads pressed while the password is shown";

#[derive(Clone, Copy, PartialEq)]
enum NegativeControl {
    /// The field turns into a plain text box while shown, as vercel's does.
    PlainTextBox,
    /// The field is named by whether its password is shown.
    FieldRenamed,
    /// The field doesn't read as read-only.
    ReadOnlyUnsaid,
    /// The password is shown from the start.
    ShownAtStart,
    /// A text on the page reads the password while it is shown.
    PasswordEchoed,
    /// A slider reads the password, a number, as its value while it is shown.
    PasswordAsValue,
    /// The button's name follows the state it already reads.
    ToggleRenamed,
    /// The button never reads pressed.
    NeverPressed,
    /// The button names another control as the one it controls.
    ControlsAnother,
    /// The button is no Tab stop.
    ToggleNoStop,
    /// A press on the button takes the field's focus.
    PressBlurs,
    /// A press on the button from elsewhere leaves focus there.
    PressStays,
    /// Every press on the button focuses the field, a key's too.
    KeysFocusField,
    /// Assistive technology's Click on the button focuses the field.
    ClickFocusesField,
    /// A press on the button puts the caret at the end.
    CaretToEnd,
    /// The button is disabled with the field read-only.
    ToggleDisabled,
    /// The button stays enabled with the field disabled.
    ToggleEnabled,
    /// Enter in the field presses the button too.
    EnterPresses,
    /// The app submits a password it leaves on screen.
    ShownAfterSubmit,
    /// Enter in the field submits nothing.
    SubmitLost,
    /// The app hears no change.
    ChangesUnheard,
    /// The kit leaves the warning out.
    WarningLeftOut,
    /// The warning interrupts the reader.
    WarningAssertive,
    /// The warning is named by its icon.
    WarningIcon,
    /// The warning stays once it showed.
    WarningStays,
    /// The warning stays after focus leaves the field.
    WarningOutlivesFocus,
}

use NegativeControl as No;

#[derive(Clone, Copy, Default)]
struct Config {
    disabled: bool,
    read_only: bool,
    broken: Option<NegativeControl>,
    password: &'static str,
    /// An element on the page is keyed by the password, which no one reads.
    key_holds_password: bool,
}

struct App {
    password: PasswordInputState,
    broken: Option<NegativeControl>,
    /// The key of an element beside the field.
    decoy_key: Option<&'static str>,
    /// Caps Lock as the field last heard it.
    locked: bool,
    warned: bool,
    changes: usize,
    submits: usize,
}

impl App {
    fn is(&self, broken: NegativeControl) -> bool {
        self.broken == Some(broken)
    }
}

fn input() -> PasswordInput<App> {
    PasswordInput::new("password", lens!(App => password))
        .field(|_, field| {
            field
                .size(200.0, 32.0)
                .on_submit(|s: &mut App, _: &mut Tx| {
                    s.submits += usize::from(!s.is(No::SubmitLost));
                    match s.broken {
                        Some(No::EnterPresses) => _ = s.password.secret_mut().toggle_visibility(),
                        Some(No::ShownAfterSubmit) => {}
                        _ => input().hide(s),
                    }
                })
                .on_focus_change(|s: &mut App, focused, tx: &mut Tx| {
                    if focused {
                        s.locked = tx.key_modifier_state().caps_lock();
                    }
                })
                .on_physical_input(|s: &mut App, _, tx: &mut Tx| {
                    s.locked = tx.key_modifier_state().caps_lock();
                    s.warned |= s.locked;
                    false
                })
        })
        .toggle("Show password", |_, _| {
            text("Show").size(60.0, 24.0).tab_always(true)
        })
        .caps_lock(WARNING, |_| text("⇪ Caps Lock"))
        .on_change(|s: &mut App, _: &mut Tx| {
            s.changes += usize::from(!s.is(No::ChangesUnheard));
        })
}

/// What a kit would write by hand in place of the adapter's press.
fn pressed_by_hand(s: &mut App, tx: &mut Tx) {
    s.password.secret_mut().toggle_visibility();
    let focuses = match tx.focused() {
        Some("password") => false,
        Some("password/toggle") => s.is(No::KeysFocusField),
        _ => !s.is(No::PressStays) && !s.is(No::PressBlurs),
    };
    if focuses {
        tx.focus("password", false);
    }
}

fn break_field(s: &App, field: El) -> El {
    let shown = s.password.secret().is_revealed();
    match s.broken {
        Some(No::PlainTextBox) if shown => stop("password")
            .role("textbox")
            .size(200.0, 32.0)
            .label("Password"),
        Some(No::FieldRenamed) if shown => field.label("Shown"),
        Some(No::ReadOnlyUnsaid) => field.read_only(false),
        _ => field,
    }
}

fn break_toggle(s: &App, toggle: El) -> El {
    let shown = s.password.secret().is_revealed();
    match s.broken {
        Some(No::ToggleRenamed) if shown => toggle.label("Hide password"),
        Some(No::NeverPressed) => toggle.checked(false),
        Some(No::ControlsAnother) => toggle.controls("before"),
        Some(No::ToggleNoStop) => toggle.focusable(false),
        Some(No::PressBlurs) => toggle
            .preserve_focus_on_press(false)
            .on_press(pressed_by_hand),
        Some(No::PressStays | No::KeysFocusField | No::ClickFocusesField) => {
            toggle.on_press(pressed_by_hand)
        }
        Some(No::CaretToEnd) => toggle.chain_on_press(|s: &mut App, _: &mut Tx| {
            let end = s.password.secret().len();
            s.password.secret_mut().set_caret(end);
        }),
        Some(No::ToggleDisabled) => toggle.disabled(true),
        Some(No::ToggleEnabled) => toggle.disabled(false),
        _ => toggle,
    }
}

fn break_warning(s: &App, warning: Option<El>) -> Option<El> {
    let by_hand = || {
        text(WARNING)
            .key("password/caps-lock")
            .role("status")
            .label(WARNING)
            .live_region(LiveRegion::Polite)
    };
    match s.broken {
        Some(No::WarningLeftOut) => None,
        Some(No::WarningAssertive) => warning.map(|w| w.live_region(LiveRegion::Assertive)),
        Some(No::WarningIcon) => warning.map(|w| w.label("⇪ Caps Lock")),
        Some(No::WarningStays) => s.warned.then(by_hand),
        Some(No::WarningOutlivesFocus) => s.locked.then(by_hand),
        _ => warning,
    }
}

fn stop(key: &'static str) -> El {
    el().key(key)
        .role("button")
        .size(40.0, 20.0)
        .label(key)
        .focusable(true)
        .tab_always(true)
}

fn readout(key: &'static str, count: usize) -> El {
    el().key(key)
        .role("status")
        .label(count.to_string())
        .size(40.0, 24.0)
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let parts = input().view(s, cx, "Password");
    let secret = s.password.secret();
    let echoed = s.is(No::PasswordEchoed) && secret.is_revealed();
    let valued = s.is(No::PasswordAsValue) && secret.is_revealed();
    col()
        .size(400.0, 300.0)
        .child(stop("before"))
        .child(break_field(s, parts.field))
        .child(break_toggle(s, parts.toggle))
        .children(break_warning(s, parts.caps_lock))
        .child(stop("after"))
        .child(readout("changes", s.changes))
        .child(readout("submits", s.submits))
        .children(echoed.then(|| secret.expose_secret(|password| text(password))))
        .children(valued.then(|| secret.expose_secret(slider_of)))
        .children(s.decoy_key.map(|key| text("Notice").key(key)))
}

/// A slider whose value is `password`, read as a number.
fn slider_of(password: &str) -> El {
    let value = password.parse().expect("a password of digits");
    el().key("level")
        .role("slider")
        .label("Level")
        .size(80.0, 24.0)
        .range_value(value, 0.0, 1000.0)
}

fn check(c: Config) -> Result<usize, PatternError> {
    let app = App {
        password: PasswordInputState::new(),
        broken: c.broken,
        decoy_key: c.key_holds_password.then_some(c.password),
        locked: false,
        warned: false,
        changes: 0,
        submits: 0,
    };
    let mut rt = Runtime::new(app, view, (400.0, 300.0), Env::default());
    rt.update(move |s, _| {
        input().set_disabled(s, c.disabled);
        input().set_read_only(s, c.read_only);
        let secret = s.password.secret_mut();
        if c.disabled || c.read_only {
            secret.replace_str(c.password);
        }
        secret.set_revealed(c.broken == Some(No::ShownAtStart));
    });
    rt.frame(0.0);
    let pattern = PasswordInputPattern {
        field_key: "password".into(),
        name: "Password".into(),
        toggle_key: "password/toggle".into(),
        toggle_name: "Show password".into(),
        caps_lock_key: "password/caps-lock".into(),
        caps_lock_words: WARNING.into(),
        before_key: "before".into(),
        after_key: "after".into(),
        password: c.password.into(),
        disabled: c.disabled,
        read_only: c.read_only,
        changes_key: "changes".into(),
        submits_key: "submits".into(),
    };
    let checked = check_pattern(&mut rt, Pattern::PasswordInput(Box::new(pattern)));
    checked.map(|report| report.assertions)
}

const ENABLED: Config = Config {
    disabled: false,
    read_only: false,
    broken: None,
    password: PASSWORD,
    key_holds_password: false,
};
const READ_ONLY: Config = Config {
    read_only: true,
    ..ENABLED
};
const DISABLED: Config = Config {
    disabled: true,
    ..ENABLED
};

fn fails_at(c: Config, broken: NegativeControl, step: &str) {
    let broken = Some(broken);
    match check(Config { broken, ..c }) {
        Err(PatternError::Assertion { step: at, .. }) => assert_eq!(at, step),
        other => panic!("the broken password input passed: {other:?}"),
    }
}

#[test]
fn a_password_typed_shown_and_submitted() {
    let assertions = check(ENABLED).unwrap();
    assert!(assertions > 400, "{assertions}");
}

#[test]
fn a_read_only_password_is_shown_and_not_changed() {
    let assertions = check(READ_ONLY).unwrap();
    assert!(assertions > 400, "{assertions}");
}

#[test]
fn a_disabled_password_takes_nothing() {
    let assertions = check(DISABLED).unwrap();
    assert!(assertions > 50, "{assertions}");
}

#[test]
fn a_field_that_says_the_wrong_thing_fails() {
    fails_at(
        ENABLED,
        No::PlainTextBox,
        "a press on the button shows the password: the field's role and name",
    );
    fails_at(
        ENABLED,
        No::FieldRenamed,
        "a press on the button shows the password: the field's role and name",
    );
    fails_at(
        READ_ONLY,
        No::ReadOnlyUnsaid,
        "start: the field's disabled and read-only",
    );
}

#[test]
fn a_password_the_tree_reads_fails() {
    fails_at(
        ENABLED,
        No::PasswordEchoed,
        "a press on the button shows the password: nothing reads the password",
    );
}

#[test]
fn a_password_with_quotes_and_backslashes_the_tree_reads_fails() {
    let c = Config {
        password: r#"a"b\c"#,
        ..ENABLED
    };
    fails_at(
        c,
        No::PasswordEchoed,
        "a press on the button shows the password: nothing reads the password",
    );
}

#[test]
fn a_password_of_digits_in_the_layout_passes() {
    // The field is 32 points tall, so its bounds hold the number 32, which no one reads.
    let c = Config {
        password: "32",
        ..ENABLED
    };
    let assertions = check(c).unwrap();
    assert!(assertions > 400, "{assertions}");
}

#[test]
fn a_password_read_as_a_value_fails() {
    let c = Config {
        password: "739",
        ..ENABLED
    };
    fails_at(
        c,
        No::PasswordAsValue,
        "a press on the button shows the password: nothing reads the password",
    );
}

#[test]
fn a_key_that_holds_the_password_passes() {
    // Keys are for programs: Rune puts them in the tree, and no reader speaks them.
    let c = Config {
        password: r#"a"b\c"#,
        key_holds_password: true,
        ..ENABLED
    };
    let assertions = check(c).unwrap();
    assert!(assertions > 400, "{assertions}");
}

#[test]
fn a_button_that_says_the_wrong_thing_fails() {
    fails_at(ENABLED, No::ShownAtStart, &format!("start: {PRESSED}"));
    fails_at(
        ENABLED,
        No::ToggleRenamed,
        "a press on the button shows the password: the button's role and name",
    );
    fails_at(
        ENABLED,
        No::NeverPressed,
        &format!("a press on the button shows the password: {PRESSED}"),
    );
    fails_at(
        ENABLED,
        No::ControlsAnother,
        "start: the button controls the field",
    );
    let disabled = "start: the button's disabled";
    fails_at(READ_ONLY, No::ToggleDisabled, disabled);
    fails_at(DISABLED, No::ToggleEnabled, disabled);
}

#[test]
fn focus_in_the_wrong_place_fails() {
    fails_at(
        ENABLED,
        No::PressBlurs,
        "a press on the button shows the password: focus and its ring",
    );
    fails_at(
        ENABLED,
        No::PressStays,
        "a press on the button from elsewhere focuses the field: focus and its ring",
    );
    fails_at(
        ENABLED,
        No::KeysFocusField,
        "Space presses the button: focus and its ring",
    );
    fails_at(
        ENABLED,
        No::ClickFocusesField,
        "assistive technology's Click on the button: focus and its ring",
    );
    fails_at(
        ENABLED,
        No::ToggleNoStop,
        "Tab onto the button: focus and its ring",
    );
}

#[test]
fn a_caret_moved_by_the_button_fails() {
    fails_at(
        ENABLED,
        No::CaretToEnd,
        "Backspace at the start deletes nothing: changes",
    );
}

#[test]
fn callbacks_miscounted_fail() {
    fails_at(ENABLED, No::ChangesUnheard, "typing the password: changes");
    fails_at(
        ENABLED,
        No::SubmitLost,
        "Enter in the field submits and hides the password: submits",
    );
    fails_at(
        ENABLED,
        No::ShownAfterSubmit,
        &format!("Enter in the field submits and hides the password: {PRESSED}"),
    );
    fails_at(
        ENABLED,
        No::EnterPresses,
        &format!("Enter submits again and shows nothing: {PRESSED}"),
    );
}

#[test]
fn a_warning_missing_rude_or_late_to_leave_fails() {
    let warning = "the Caps Lock warning, a polite status";
    let on = format!("Caps Lock on in the field: {warning}");
    fails_at(ENABLED, No::WarningLeftOut, &on);
    fails_at(ENABLED, No::WarningAssertive, &on);
    fails_at(ENABLED, No::WarningIcon, &on);
    let off = format!("Caps Lock off in the field: {warning}");
    fails_at(ENABLED, No::WarningStays, &off);
    let left = format!("focus leaves with Caps Lock on: {warning}");
    fails_at(ENABLED, No::WarningOutlivesFocus, &left);
}
