use rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, Tx, col, el, text};
use rune_ui_behaviors::testing::{
    ExpectedInlineValue, InlineEditPattern, Pattern, PatternError, check_pattern,
};
use rune_ui_behaviors::{InlineEdit, InlineEditState, lens};
use ui_behaviors::inline_edit::{EndReason, Start, StartReason};

const HINT: &str = "Press Enter to edit";
const VALUES: [(&str, &str, &str); 3] = [
    ("heading", "Crew", "Title"),
    ("listitem", "Ada", "Name 1"),
    ("listitem", "Bob", "Name 2"),
];
/// The value the app refuses to leave empty.
const NAMED: usize = 1;
const LOCKED: usize = 2;

/// Each is a mistake of the app's or the kit's around the adapter.
#[derive(Clone, Copy, Debug, PartialEq)]
enum NegativeControl {
    NoHint,
    /// The value is wired by hand, without the action.
    NoAction,
    /// The value is wired by hand, with an action that does nothing.
    DeadAction,
    RoleReplaced,
    NameReplaced,
    NotATabStop,
    LockedIsATabStop,
    LockedHint,
    LockedAction,
    LockedStarts,
    /// The app's own key handler on the value takes Enter.
    EnterTaken,
    F2Taken,
    SpaceStarts,
    /// The app starts from a double click with the text typed in, so it isn't selected.
    DoubleClickTypes,
    /// The app adds a typed character to the value's text.
    TypedCharacterAdded,
    /// The app moves focus when editing starts.
    StartMovesFocus,
    InputNamedForAll,
    /// The kit's field takes one line, or several, when the pattern says otherwise.
    OtherField,
    /// The kit's field saves on Escape.
    EscapeSaves,
    /// The kit's field saves on every Enter, a held one's repeats too.
    HeldEnterSaves,
    /// The kit's field saves on Shift+Enter in several lines.
    ShiftEnterSaves,
    /// The kit's field puts the text back when focus leaves it.
    LeavingCancels,
    /// The commit accepts text and stores nothing.
    SaveLost,
    /// The app saves whenever editing ends, changed or not.
    SavesUnchanged,
    /// An Enter that saves also does what the default button does.
    EnterPressesDefault,
    EndMovesFocus,
    EmptyAccepted,
    /// Refusing text, the app focuses the field, also when a press left it.
    RefusalPullsFocus,
}

use NegativeControl as Broken;

struct App {
    values: Vec<String>,
    edit: InlineEditState<usize>,
    multiline: bool,
    broken: Option<NegativeControl>,
    saves: usize,
    keys: usize,
    defaults: usize,
}

impl App {
    fn is(&self, broken: NegativeControl) -> bool {
        self.broken == Some(broken)
    }
}

fn commit(s: &mut App, &i: &usize, text: &str, _: EndReason, tx: &mut Tx) -> bool {
    s.saves += 1;
    if i == NAMED && text.is_empty() && !s.is(Broken::EmptyAccepted) {
        if s.is(Broken::RefusalPullsFocus) {
            tx.focus("edit/input", true);
        }
        return false;
    }
    if !s.is(Broken::SaveLost) {
        s.values[i] = text.to_owned();
    }
    true
}

fn editor(s: &App) -> InlineEdit<App, usize> {
    let edit = InlineEdit::new(
        "edit",
        lens!(App => edit),
        |s: &App, &i| s.values[i].clone(),
        commit,
    )
    .editable(|_, &i| i != LOCKED)
    .label(|s: &App, &i| match s.is(Broken::InputNamedForAll) {
        true => "Edit".to_owned(),
        false => VALUES[i].2.to_owned(),
    })
    .field(field)
    .on_start(|s: &mut App, _, _, tx| {
        if s.is(Broken::StartMovesFocus) {
            tx.focus("before", true);
        }
    })
    .on_end(|s: &mut App, _, reason, tx| {
        match s.broken {
            Some(Broken::SavesUnchanged) if reason.saves() => s.saves += 1,
            Some(Broken::EnterPressesDefault) if matches!(reason, EndReason::Enter(_)) => {
                s.defaults += 1;
            }
            Some(Broken::EndMovesFocus) => tx.focus("before", true),
            _ => {}
        };
    });
    match s.multiline != s.is(Broken::OtherField) {
        true => edit.multiline(),
        false => edit,
    }
}

/// The kit's field, whose own handlers hear keys and focus before the adapter's.
fn field(_: &App, field: El) -> El {
    field
        .size(200.0, 40.0)
        .on_input_key(|s: &mut App, ev: &KeyEvent, tx: &mut Tx| {
            let saves = match s.broken {
                Some(Broken::EscapeSaves) => ev.key == Key::Escape,
                Some(Broken::HeldEnterSaves) => ev.key == Key::Enter,
                Some(Broken::ShiftEnterSaves) => ev.key == Key::Enter && ev.mods.shift,
                _ => false,
            };
            if saves {
                editor(s).end(s, EndReason::Programmatic, tx);
            }
            saves
        })
        .on_focus_change(|s: &mut App, focused, tx: &mut Tx| {
            if !focused && s.is(Broken::LeavingCancels) {
                editor(s).end(s, EndReason::Cancelled, tx);
            }
        })
}

/// The app's own key handler on a value, which hears a key before the adapter's.
fn own_key(s: &mut App, i: usize, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let edit = editor(s);
    let start = Start::new(StartReason::EditKey);
    match (&ev.key, s.broken) {
        (Key::Enter, Some(Broken::EnterTaken)) => true,
        (Key::Function(2), Some(Broken::F2Taken)) => true,
        (Key::Text(c), Some(Broken::SpaceStarts)) if c == " " => edit.start(s, &i, start, tx),
        (Key::Text(c), Some(Broken::TypedCharacterAdded))
            if c != " " && ev.mods == Mods::default() =>
        {
            let mut start = Start::new(StartReason::Typed);
            start.text = Some(format!("{}{c}", s.values[i]));
            edit.start(s, &i, start, tx)
        }
        _ => false,
    }
}

fn double_press(i: usize, text: fn(&App, usize) -> Option<String>) -> impl Fn(&mut App, &mut Tx) {
    move |s, tx| {
        let mut start = Start::new(StartReason::DoubleClick);
        start.text = text(s, i);
        editor(s).start(s, &i, start, tx);
    }
}

fn value(s: &App, cx: &Cx<App>, i: usize) -> El {
    let edit = editor(s);
    if let Some(input) = edit.input(s, cx, &i) {
        return input;
    }
    let shown = el()
        .role(VALUES[i].0)
        .size(200.0, 40.0)
        .child(text(s.values[i].clone()))
        .on_key(move |s: &mut App, ev: &KeyEvent, tx: &mut Tx| own_key(s, i, ev, tx))
        .a11y_action("copy", "Copy", |_: &mut App, _: &mut Tx| {});
    if i == LOCKED {
        let shown = edit.value(s, cx, &i, shown).description("Set by the owner");
        return match s.broken {
            Some(Broken::LockedIsATabStop) => shown.focusable(true),
            Some(Broken::LockedHint) => shown.description(HINT),
            Some(Broken::LockedAction) => {
                shown.a11y_action("edit", "Edit", |_: &mut App, _: &mut Tx| {})
            }
            // The app gives every row the same double press, over an editor with no lock.
            Some(Broken::LockedStarts) => shown.on_double_press(move |s: &mut App, tx: &mut Tx| {
                let start = Start::new(StartReason::DoubleClick);
                editor(s).editable(|_, _| true).start(s, &i, start, tx);
            }),
            _ => shown,
        };
    }
    match s.broken {
        Some(Broken::NoAction | Broken::DeadAction) => {
            let by_hand = shown
                .key(edit.value_key(&i))
                .focusable(true)
                .description(HINT)
                .on_double_press(double_press(i, |_, _| None))
                .chain_on_key(move |s: &mut App, ev: &KeyEvent, tx: &mut Tx| {
                    editor(s).on_shown_key(s, &i, ev, tx)
                });
            match s.is(Broken::DeadAction) {
                true => by_hand.a11y_action("edit", "Edit", |_: &mut App, _: &mut Tx| {}),
                false => by_hand,
            }
        }
        Some(Broken::NoHint) => edit.value(s, cx, &i, shown).description(""),
        Some(Broken::RoleReplaced) => edit.value(s, cx, &i, shown).role("button"),
        Some(Broken::NameReplaced) => edit.value(s, cx, &i, shown).label(VALUES[i].2),
        Some(Broken::NotATabStop) => edit.value(s, cx, &i, shown).focusable(false),
        Some(Broken::DoubleClickTypes) => edit
            .value(s, cx, &i, shown)
            .on_double_press(double_press(i, |s, i| Some(s.values[i].clone()))),
        _ => edit.value(s, cx, &i, shown),
    }
}

fn stop(key: &'static str) -> El {
    el().key(key)
        .role("button")
        .size(40.0, 20.0)
        .label(key)
        .focusable(true)
}

fn readout(key: &'static str, count: usize) -> El {
    el().key(key)
        .role("status")
        .label(count.to_string())
        .size(40.0, 20.0)
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    // A value's width would ease over many frames as its text changes, and the checker waits for
    // a still tree.
    col()
        .instant_changes()
        .size(400.0, 360.0)
        .child(stop("before"))
        .child(
            col()
                .children((0..VALUES.len()).map(|i| value(s, cx, i)))
                .on_key(|s: &mut App, _: &KeyEvent, _: &mut Tx| {
                    s.keys += 1;
                    false
                }),
        )
        .child(stop("after"))
        .child(readout("saves", s.saves))
        .child(readout("keys", s.keys))
        .child(
            readout("default", s.defaults)
                .role("button")
                .on_press(|s: &mut App, _: &mut Tx| s.defaults += 1)
                .focusable(false)
                .default_button(),
        )
}

/// What value `i` holds at the start: the title takes two lines where the field does.
fn text_at_start(i: usize, multiline: bool) -> &'static str {
    match (i, multiline) {
        (0, true) => "Crew\nof three",
        _ => VALUES[i].1,
    }
}

fn pattern(multiline: bool) -> Pattern {
    let values = VALUES.iter().enumerate().map(|(i, (role, _, name))| {
        let role = match *role {
            "listitem" => "list-item",
            role => role,
        };
        ExpectedInlineValue {
            key: format!("edit/value/{i}"),
            role: role.into(),
            text: text_at_start(i, multiline).into(),
            input_name: (*name).into(),
            editable: i != LOCKED,
            refuses: (i == NAMED).then(String::new),
        }
    });
    Pattern::InlineEdit(Box::new(InlineEditPattern {
        values: values.collect(),
        input_key: "edit/input".into(),
        multiline,
        hint: HINT.into(),
        action: "Edit".into(),
        texts: ["Night shift".into(), "Zoë".into()],
        before_key: "before".into(),
        after_key: "after".into(),
        saves_key: "saves".into(),
        keys_key: "keys".into(),
        default_button_key: "default".into(),
    }))
}

fn run(multiline: bool, broken: Option<NegativeControl>) -> Runtime<App> {
    let app = App {
        values: (0..VALUES.len())
            .map(|i| text_at_start(i, multiline).to_owned())
            .collect(),
        edit: InlineEditState::new(),
        multiline,
        broken,
        saves: 0,
        keys: 0,
        defaults: 0,
    };
    let mut rt = Runtime::new(app, view, (400.0, 360.0), Env::default());
    rt.frame(0.0);
    rt
}

fn passes(multiline: bool) {
    match check_pattern(&mut run(multiline, None), pattern(multiline)) {
        Ok(report) => assert!(report.assertions > 600, "{}", report.assertions),
        other => panic!("{other:?}"),
    }
}

fn fails_in(multiline: bool, broken: NegativeControl, step: &str) {
    match check_pattern(&mut run(multiline, Some(broken)), pattern(multiline)) {
        Err(PatternError::Assertion { step: at, .. }) => {
            assert!(
                at.starts_with(step),
                "{broken:?} failed at {at:?}, not {step:?}"
            );
        }
        other => panic!("the broken inline edit passed: {broken:?} {other:?}"),
    }
}

fn fail(cases: &[(NegativeControl, &str)]) {
    for &(broken, step) in cases {
        fails_in(false, broken, step);
    }
}

#[test]
fn a_title_and_a_list_with_a_locked_name() {
    passes(false);
}

#[test]
fn values_of_several_lines() {
    passes(true);
}

#[test]
fn a_value_that_reads_wrong_fails() {
    let words = "start: edit/value/0 says whether and how it can be edited";
    let shown = "start: edit/value/0 reads its role and its text";
    fail(&[
        (Broken::NoHint, words),
        (Broken::NoAction, words),
        (Broken::RoleReplaced, shown),
        (Broken::NameReplaced, shown),
    ]);
    let locked = "start: edit/value/2 says whether and how it can be edited";
    fail(&[(Broken::LockedHint, locked), (Broken::LockedAction, locked)]);
}

#[test]
fn tab_stops_other_than_the_values_that_can_be_edited_fail() {
    fail(&[
        (
            Broken::NotATabStop,
            "Tab onto edit/value/0: focus and its ring",
        ),
        (
            Broken::LockedIsATabStop,
            "Tab past the values: focus and its ring",
        ),
    ]);
}

#[test]
fn a_start_that_is_missing_or_shows_the_wrong_text_fails() {
    fail(&[
        (
            Broken::EnterTaken,
            "Enter on edit/value/0 edits its text, selected: text fields",
        ),
        (
            Broken::F2Taken,
            "F2 on edit/value/0 edits its text, selected: text fields",
        ),
        (
            Broken::DoubleClickTypes,
            "a double click on edit/value/0 edits its text, selected: the field's selection",
        ),
        (
            Broken::DeadAction,
            "the \"Edit\" action on edit/value/0 edits its text, selected: text fields",
        ),
        (
            Broken::TypedCharacterAdded,
            "characters typed on edit/value/0 start over: the field's role, name and text",
        ),
        (
            Broken::InputNamedForAll,
            "Enter on edit/value/0 edits its text, selected: the field's role, name and text",
        ),
        (
            Broken::OtherField,
            "Enter on edit/value/0 edits its text, selected: the field's role, name and text",
        ),
        (
            Broken::StartMovesFocus,
            "Enter on edit/value/0 edits its text, selected: focus",
        ),
    ]);
    fails_in(
        true,
        Broken::DoubleClickTypes,
        "a double click on edit/value/0 edits its text, selected: the field's selection",
    );
}

#[test]
fn a_start_the_pattern_forbids_fails() {
    fail(&[
        (
            Broken::SpaceStarts,
            "Space on edit/value/0 reaches the app: text fields",
        ),
        (
            Broken::LockedStarts,
            "a double click on edit/value/2 starts nothing: text fields",
        ),
    ]);
}

#[test]
fn an_end_that_keeps_the_wrong_text_fails() {
    fail(&[
        (
            Broken::EscapeSaves,
            "Escape after Enter puts the text back: edit/value/0 reads",
        ),
        (Broken::SaveLost, "Enter saves: edit/value/0 reads"),
        (
            Broken::LeavingCancels,
            "a press elsewhere saves and leaves focus there: edit/value/0 reads",
        ),
        (
            Broken::EmptyAccepted,
            "Tab on text the app refuses keeps the field and its focus: text fields",
        ),
    ]);
}

#[test]
fn an_end_that_saves_too_often_or_presses_the_default_button_fails() {
    let counts = "saves, keys that reached the app and default presses";
    fail(&[
        (Broken::SavesUnchanged, &format!("Enter saves: {counts}")),
        (
            Broken::EnterPressesDefault,
            &format!("Enter saves: {counts}"),
        ),
    ]);
}

#[test]
fn an_end_from_a_key_the_field_keeps_fails() {
    fail(&[(
        Broken::HeldEnterSaves,
        "Enter held on text the app refuses asks once: saves, keys that reached the app",
    )]);
    fails_in(
        true,
        Broken::ShiftEnterSaves,
        "Shift+Enter is a new line: text fields",
    );
}

#[test]
fn focus_sent_elsewhere_fails() {
    fail(&[
        (
            Broken::EndMovesFocus,
            "Escape after Enter puts the text back: focus and its ring",
        ),
        (
            Broken::RefusalPullsFocus,
            "a press elsewhere with text the app refuses leaves focus there: focus",
        ),
    ]);
}
