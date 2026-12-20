use rune::{Color, Cx, El, Tx, oklch, row, text};
use rune_ui_behaviors::testing::{PasswordInputPattern, Pattern};
use rune_ui_behaviors::{PasswordInput, PasswordInputState, PasswordKind, lens};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

const CAPS_LOCK: &str = "Caps Lock is on";

/// What the field asks for: its name, the kind a password manager hears, and a password the
/// story's checker types.
#[derive(Clone, Copy)]
pub struct Config {
    name: &'static str,
    kind: PasswordKind,
    password: &'static str,
}

const SIGN_IN: Config = Config {
    name: "Password",
    kind: PasswordKind::Current,
    password: "hunter2",
};

const NEW_PASSWORD: Config = Config {
    name: "New password",
    kind: PasswordKind::New,
    password: "correct horse",
};

pub struct PasswordInputStory {
    config: Config,
    password: PasswordInputState,
    changes: usize,
    submits: usize,
    slot: Slot,
}

staged!(PasswordInputStory);

fn with(config: Config) -> PasswordInputStory {
    PasswordInputStory {
        config,
        password: PasswordInputState::new(),
        changes: 0,
        submits: 0,
        slot: Slot::default(),
    }
}

fn password() -> PasswordInput<PasswordInputStory> {
    PasswordInput::new("password", lens!(PasswordInputStory => password))
}

/// The field, the button and the warning as this gallery draws them. Enter submits, and hides
/// the password first.
fn input(p: Pal, kind: PasswordKind, red: Color) -> PasswordInput<PasswordInputStory> {
    password()
        .kind(kind)
        .text_style(look::BODY)
        .field(move |_, field| {
            let submit = |s: &mut PasswordInputStory, _: &mut Tx| {
                password().hide(s);
                s.submits += 1;
            };
            look::field(p, field).w(240.0).on_submit(submit)
        })
        .toggle("Show password", move |_, shown| {
            let fill = if shown { p.accent_soft } else { p.surface };
            look::button(p, "Show").fill(fill).tab_always(true)
        })
        .caps_lock(CAPS_LOCK, move |_| {
            row()
                .gap(5.0)
                .center_y()
                .child(text("⇪").font(look::SMALL_STRONG).color(red))
                .child(text(CAPS_LOCK).font(look::SMALL).color(red))
        })
        .on_change(|s: &mut PasswordInputStory, _| s.changes += 1)
}

fn view(s: &PasswordInputStory, cx: &mut Cx<PasswordInputStory>) -> El {
    let p = look::pal(cx);
    let c = s.config;
    let red = oklch(if cx.system_dark() { 0.72 } else { 0.5 }, 0.18, 27.0);
    let parts = input(p, c.kind, red).view(s, cx, c.name);
    look::page(p, "Password input", "Show puts the password on screen and leaves focus, the caret and the selection in the field. Turn Caps Lock on in the field to see the warning. A screen reader never reads the password, shown or hidden. Enter submits, which hides it. Switching to another window or leaving the page hides it too.")
        // Rune tells the view's root when the window goes inactive. Coming back shows nothing.
        .on_window_focus(|s: &mut PasswordInputStory, active, _| {
            if !active {
                password().hide(s);
            }
        })
        .child(row().child(look::stop::<PasswordInputStory>(p, "before", "Before")))
        .child(look::label(p, c.name))
        .child(row().gap(8.0).child(parts.field).child(parts.toggle))
        .children(parts.caps_lock)
        .child(row().child(look::stop::<PasswordInputStory>(p, "after", "After")))
        .child(
            look::readouts()
                .child(look::readout(p, "changes", "Changes", s.changes))
                .child(look::readout(p, "submits", "Submits", s.submits)),
        )
}

/// A browser can hide the page and leave the window active, as Back does, so the root's
/// `on_window_focus` hears nothing. Rune wakes the poll as the window hides. It says the state
/// changed, or the page comes back with the letters and the button still pressed.
fn poll(s: &mut PasswordInputStory, _: f64, tx: &mut Tx) -> bool {
    if tx.window_visible() || !s.password.secret().is_revealed() {
        return false;
    }
    password().hide(s);
    true
}

fn pattern(s: &PasswordInputStory) -> Pattern {
    let c = s.config;
    Pattern::PasswordInput(Box::new(PasswordInputPattern {
        field_key: "password".into(),
        name: c.name.into(),
        toggle_key: "password/toggle".into(),
        toggle_name: "Show password".into(),
        caps_lock_key: "password/caps-lock".into(),
        caps_lock_words: CAPS_LOCK.into(),
        before_key: "before".into(),
        after_key: "after".into(),
        password: c.password.into(),
        disabled: false,
        read_only: false,
        changes_key: "changes".into(),
        submits_key: "submits".into(),
    }))
}

const SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to the field"),
    Step::key(Press::Text("k"), "Type k"),
    Step::key(Press::Text("i"), "i"),
    Step::key(Press::Text("t"), "t"),
    Step::key(Press::Text("e"), "e"),
    Step::key(Press::Tab, "Tab to the button"),
    Step::key(Press::Space, "Space shows the password"),
    Step::key(Press::Enter, "Enter hides it"),
    Step::key(Press::Space, "Space shows it again"),
    Step::key(Press::Tab, "Shift+Tab back to the field").shift(),
    Step::key(Press::Text("s"), "Type s where the caret was"),
    Step::key(Press::Enter, "Enter submits and hides it"),
];

pub static DEF: Def<PasswordInputStory> = Def {
    path: "Inputs/Password input",
    init: || with(SIGN_IN),
    view,
    poll: Some(poll),
    size: (720.0, 420.0),
    widget: "password",
    variants: &[
        Variant {
            name: "Sign in",
            apply: |_| {},
            start: "before",
            script: SCRIPT,
            pattern: Some(pattern),
        },
        Variant {
            name: "New password",
            apply: |s| *s = with(NEW_PASSWORD),
            start: "before",
            script: SCRIPT,
            pattern: Some(pattern),
        },
    ],
};
