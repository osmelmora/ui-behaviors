//! `InlineEdit` as an app uses it: a title and a list of names, edited in place, on the page, in
//! a dialog and in a popover, and a host that keeps focus itself, as a grid does.

use std::fmt;

use crate::common;

use common::drive::*;
use rune::rune_a11y::{Action as Ak, ActionData};
use rune::rune_json::json;
use rune::{Cx, El, Env, Ime, Key, KeyEvent, Mods, Runtime, Transition, Tx, col, el, row, text};
use rune_ui_behaviors::{
    Dialog, InlineEdit, InlineEditState, Layer, Popover, Window, lens, window,
};
use ui_behaviors::inline_edit::{EndReason, Start, StartReason};
use ui_behaviors::{Direction, Overlays};

const WINDOW: Window<App> = window!(App => overlays);
const INPUT: &str = "edit/input";
const TITLE: &str = "edit/value/title";
const ADA: &str = "edit/value/name-1";
const BOB: &str = "edit/value/name-2";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Field {
    Title,
    Name(usize),
}

impl fmt::Display for Field {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Field::Title => write!(f, "title"),
            Field::Name(n) => write!(f, "name-{n}"),
        }
    }
}

const FIELDS: [Field; 3] = [Field::Title, Field::Name(1), Field::Name(2)];

#[derive(Clone, Copy, Default, PartialEq)]
enum Place {
    #[default]
    Page,
    Dialog,
    Popover,
}

#[derive(Default)]
struct App {
    overlays: Overlays,
    /// The title, and the names after it.
    values: Vec<String>,
    edit: InlineEditState<Field>,
    place: Place,
    /// A value's element holds the input, instead of giving it its place.
    holds_input: bool,
    multiline: bool,
    /// Tab moves on to the next value.
    tab_moves_on: bool,
    /// The app draws no values and no input.
    hidden: bool,
    locked: Option<Field>,
    /// The values' own key handler takes "t".
    takes_t: bool,
    /// Refusing a save, the app focuses this.
    refusal_focuses: Option<&'static str>,
    /// The value the host that keeps focus has active.
    active: usize,
    log: Vec<String>,
    passed: Vec<String>,
    defaults: usize,
}

fn index(field: Field) -> usize {
    match field {
        Field::Title => 0,
        Field::Name(n) => n,
    }
}

fn editor() -> InlineEdit<App, Field> {
    InlineEdit::new(
        "edit",
        lens!(App => edit),
        |s: &App, &field| s.values[index(field)].clone(),
        |s: &mut App, &field, text, reason, tx| {
            s.log.push(format!("commit {field} {text:?} {reason:?}"));
            if text.is_empty() {
                if let Some(key) = s.refusal_focuses {
                    tx.focus(key, true);
                }
                return false;
            }
            s.values[index(field)] = text.to_owned();
            true
        },
    )
    .editable(|s, field| s.locked != Some(*field))
    .label(|_, field| match field {
        Field::Title => "Title".to_owned(),
        Field::Name(n) => format!("Name {n}"),
    })
    .field(|_, field| field.size(200.0, 24.0))
    .on_start(|s: &mut App, field, reason, _| s.log.push(format!("start {field} {reason:?}")))
    .on_end(|s: &mut App, &field, reason, tx| {
        s.log.push(format!("end {field} {reason:?}"));
        if let (true, EndReason::Tab(Direction::Forward)) = (s.tab_moves_on, reason) {
            tx.focus(editor().value_key(&FIELDS[index(field) + 1]), true);
        }
    })
}

fn page_editor(s: &App) -> InlineEdit<App, Field> {
    match s.multiline {
        true => editor().multiline(),
        false => editor(),
    }
}

fn value(s: &App, cx: &Cx<App>, field: Field) -> El {
    let role = match field {
        Field::Title => "heading",
        Field::Name(_) => "listitem",
    };
    let shown =
        el().role(role)
            .size(200.0, 24.0)
            .on_key(|s: &mut App, ev: &KeyEvent, _: &mut Tx| {
                s.takes_t && ev.key == Key::Text("t".into())
            });
    let edit = page_editor(s);
    match edit.input(s, cx, &field) {
        Some(input) if s.holds_input => edit.value(s, cx, &field, shown.child(input)),
        Some(input) => input,
        None => {
            let words = text(s.values[index(field)].clone());
            edit.value(s, cx, &field, shown.child(words))
        }
    }
}

fn pressed(key: &'static str, press: impl Fn(&mut App, &mut Tx) + 'static) -> El {
    button(key).preserve_focus_on_press(true).on_press(press)
}

fn values(s: &App, cx: &Cx<App>) -> El {
    let mut page = col().child(button("before"));
    if !s.hidden {
        page = page.child(value(s, cx, Field::Title)).child(
            col()
                .role("list")
                .label("Names")
                .child(value(s, cx, Field::Name(1)))
                .child(value(s, cx, Field::Name(2))),
        );
    }
    if s.edit.model().editing().is_none() {
        page = page.child(button("rename").on_press(|s: &mut App, tx: &mut Tx| {
            let start = Start::new(StartReason::Programmatic);
            editor().start(s, &Field::Name(1), start, tx);
        }));
    }
    page.child(button("rename-bob").on_press(|s: &mut App, tx: &mut Tx| {
        let start = Start::new(StartReason::Programmatic);
        editor().start(s, &Field::Name(2), start, tx);
    }))
    .child(pressed("save", |s, tx| {
        let ended = editor().end(s, EndReason::Programmatic, tx);
        s.log.push(format!("ended {ended}"));
    }))
    .child(pressed("cancel", |s, tx| {
        editor().end(s, EndReason::Cancelled, tx);
    }))
    .child(
        pressed("default", |s, _| s.defaults += 1)
            .focusable(false)
            .default_button(),
    )
}

fn settings() -> Dialog<App> {
    Dialog::new("settings", WINDOW)
        .transition(Transition::none())
        .surface(|_| col().size(300.0, 300.0))
}

fn details() -> Popover<App> {
    Popover::new("details", WINDOW)
        .transition(Transition::none())
        .surface(|_| col().size(300.0, 300.0))
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let mut layer = Layer::new(WINDOW, s);
    let page = match s.place {
        Place::Page => values(s, cx),
        Place::Dialog => {
            col().child(
                settings().view(s, cx, "Settings", &mut layer, |s, cx, inner| {
                    col()
                        .child(inner.title(text("Settings")))
                        .child(values(s, cx))
                }),
            )
        }
        Place::Popover => {
            col().child(details().view(s, cx, "Details", &mut layer, |s, cx, _| values(s, cx)))
        }
    };
    let page = page
        .size(480.0, 420.0)
        .on_key(|s: &mut App, ev: &KeyEvent, _: &mut Tx| {
            s.passed.push(format!("{:?}", ev.key));
            false
        });
    layer
        .mount(page)
        .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
}

fn runtime_over(app: App, view: fn(&App, &mut Cx<App>) -> El) -> Runtime<App> {
    let app = App {
        values: ["Crew", "Ada", "Bob"].map(str::to_owned).into(),
        ..app
    };
    let mut rt = Runtime::new(app, view, (480.0, 420.0), Env::default());
    rt.poll = Some(|s: &mut App, now, tx| WINDOW.poll(s, now, tx));
    rt.set_full_keyboard_access(true);
    rt.frame(0.0);
    rt
}

fn runtime(app: App) -> Runtime<App> {
    runtime_over(app, view)
}

/// `key` focused on the page `app` describes, with nothing logged.
fn at(app: App, key: &'static str) -> Runtime<App> {
    let mut rt = runtime(app);
    focus(&mut rt, key);
    assert_eq!(focused(&rt), format!("{key}(ring)"));
    rt
}

/// Ada's name being edited after Enter, with nothing logged.
fn editing(app: App) -> Runtime<App> {
    let mut rt = at(app, ADA);
    plain(&mut rt, Key::Enter);
    assert_eq!(focused(&rt), "edit/input(ring)");
    take(&mut rt);
    rt
}

fn take(rt: &mut Runtime<App>) -> Vec<String> {
    std::mem::take(&mut rt.state.log)
}

fn passed(rt: &mut Runtime<App>) -> Vec<String> {
    std::mem::take(&mut rt.state.passed)
}

/// The input's text and selection, in characters.
fn input(rt: &Runtime<App>) -> (String, (u64, u64)) {
    let node = node(rt, INPUT);
    let at = |i: usize| node["selection"][i].as_u64().unwrap_or_default();
    let text = node["value"].as_str().unwrap_or_default().to_owned();
    (text, (at(1), at(3)))
}

fn select_all(rt: &mut Runtime<App>) {
    let mods = Mods {
        cmd: true,
        ..Mods::default()
    };
    key(rt, Key::Command('a'), mods);
}

fn clear(rt: &mut Runtime<App>) {
    select_all(rt);
    plain(rt, Key::Backspace);
    assert_eq!(input(rt).0, "");
}

fn double_click(rt: &mut Runtime<App>, key: &str) {
    let (x, y) = center(rt, key);
    rt.pointer_move(x, y);
    for _ in 0..2 {
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(FRAME);
    }
    rt.frame(FRAME);
}

#[test]
fn enter_and_f2_edit_the_selected_text_and_enter_saves_and_gives_focus_back() {
    for start in [Key::Enter, Key::Function(2)] {
        let mut rt = at(App::default(), ADA);
        plain(&mut rt, start);
        assert_eq!(input(&rt), ("Ada".to_owned(), (0, 3)));
        assert_eq!(focused(&rt), "edit/input(ring)");
        assert!(!has(&rt, ADA), "the input took the name's place");
        assert_eq!(take(&mut rt), ["start name-1 EditKey"]);

        typed(&mut rt, "Ida");
        plain(&mut rt, Key::Enter);
        assert_eq!(rt.state.values[1], "Ida");
        assert!(!has(&rt, INPUT));
        assert_eq!(focused(&rt), "edit/value/name-1(ring)");
        assert_eq!(
            take(&mut rt),
            [
                "commit name-1 \"Ida\" Enter(Forward)",
                "end name-1 Enter(Forward)"
            ]
        );
        assert_eq!(passed(&mut rt), Vec::<String>::new());
    }
}

#[test]
fn characters_typed_in_one_frame_all_start_over() {
    let mut rt = at(App::default(), ADA);
    for typed in ["I", "d", "a"] {
        rt.key(KeyEvent {
            key: Key::Text(typed.into()),
            mods: Mods::default(),
        });
    }
    rt.frame(FRAME);
    assert_eq!(input(&rt), ("Ida".to_owned(), (3, 3)));
    assert_eq!(take(&mut rt), ["start name-1 Typed"]);
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.values[1], "Ida");
}

#[test]
fn a_double_click_edits_the_selected_text() {
    let mut rt = runtime(App::default());
    focus(&mut rt, "before");
    double_click(&mut rt, BOB);
    assert_eq!(input(&rt), ("Bob".to_owned(), (0, 3)));
    assert_eq!(take(&mut rt), ["start name-2 DoubleClick"]);
    plain(&mut rt, Key::Escape);
    assert_eq!(focused(&rt), "edit/value/name-2(ring)");
}

#[test]
fn space_and_shortcuts_on_a_value_stay_the_apps() {
    let mut rt = at(App::default(), ADA);
    space(&mut rt);
    for (ctrl, alt, cmd) in [
        (true, false, false),
        (false, true, false),
        (false, false, true),
    ] {
        let mods = Mods {
            ctrl,
            alt,
            cmd,
            ..Mods::default()
        };
        key(&mut rt, Key::Text("x".into()), mods);
        key(&mut rt, Key::Function(2), mods);
    }
    assert_eq!(passed(&mut rt).len(), 7);
    assert_eq!(rt.state.edit.model().editing(), None);
}

#[test]
fn the_elements_own_key_handler_runs_first() {
    let takes_t = || App {
        takes_t: true,
        ..App::default()
    };
    let mut rt = at(takes_t(), ADA);
    typed(&mut rt, "t");
    assert_eq!(take(&mut rt), Vec::<String>::new());
    typed(&mut rt, "u");
    assert_eq!(take(&mut rt), ["start name-1 Typed"]);
}

#[test]
fn escape_puts_the_text_back_and_gives_focus_back() {
    let mut rt = editing(App::default());
    typed(&mut rt, "Ida");
    plain(&mut rt, Key::Escape);
    assert_eq!(rt.state.values[1], "Ada");
    assert_eq!(focused(&rt), "edit/value/name-1(ring)");
    assert_eq!(take(&mut rt), ["end name-1 Escape"]);
}

#[test]
fn escape_and_enter_in_the_input_go_no_further_than_the_edit() {
    for (place, trigger, popup) in [
        (Place::Dialog, "settings", "settings-popup"),
        (Place::Popover, "details", "details-popup"),
    ] {
        let app = App {
            place,
            ..App::default()
        };
        let mut rt = at(app, trigger);
        plain(&mut rt, Key::Enter);
        focus(&mut rt, ADA);
        plain(&mut rt, Key::Enter);
        typed(&mut rt, "Ida");
        plain(&mut rt, Key::Escape);
        assert!(has(&rt, popup) && !has(&rt, INPUT));
        assert_eq!(rt.state.values[1], "Ada");
        // The same press, still held.
        rt.repeat_key(KeyEvent {
            key: Key::Escape,
            mods: Mods::default(),
        });
        settle(&mut rt);
        assert!(has(&rt, popup), "{popup}");
        assert_eq!(focused(&rt), "edit/value/name-1(ring)");

        plain(&mut rt, Key::Enter);
        typed(&mut rt, "Ida");
        plain(&mut rt, Key::Enter);
        assert_eq!(rt.state.values[1], "Ida");
        assert_eq!(rt.state.defaults, 0);

        plain(&mut rt, Key::Escape);
        settle(&mut rt);
        assert!(!has(&rt, popup), "the next press closes {popup}");
    }
}

#[test]
fn a_held_enter_opens_the_input_once_asks_for_a_save_once_and_closes_it_once() {
    let repeat = |rt: &mut Runtime<App>| {
        for _ in 0..3 {
            rt.repeat_key(KeyEvent {
                key: Key::Enter,
                mods: Mods::default(),
            });
            rt.frame(FRAME);
        }
    };
    let mut rt = at(App::default(), ADA);
    plain(&mut rt, Key::Enter);
    repeat(&mut rt);
    assert_eq!(take(&mut rt), ["start name-1 EditKey"]);
    clear(&mut rt);
    plain(&mut rt, Key::Enter);
    repeat(&mut rt);
    assert_eq!(take(&mut rt), ["commit name-1 \"\" Enter(Forward)"]);
    typed(&mut rt, "Ada");
    plain(&mut rt, Key::Enter);
    repeat(&mut rt);
    assert_eq!(take(&mut rt), ["end name-1 Enter(Forward)"]);
    assert_eq!(rt.state.defaults, 0);
}

#[test]
fn tab_saves_and_focus_goes_back_or_where_the_app_moves_it() {
    let mut rt = editing(App::default());
    typed(&mut rt, "Ida");
    plain(&mut rt, Key::Tab);
    assert_eq!(rt.state.values[1], "Ida");
    assert_eq!(focused(&rt), "edit/value/name-1(ring)");
    take(&mut rt);

    let mut rt = editing(App {
        tab_moves_on: true,
        ..App::default()
    });
    plain(&mut rt, Key::Tab);
    assert_eq!(take(&mut rt), ["end name-1 Tab(Forward)"]);
    assert_eq!(focused(&rt), "edit/value/name-2(ring)");

    plain(&mut rt, Key::Enter);
    key(&mut rt, Key::Tab, SHIFT);
    assert_eq!(take(&mut rt)[1], "end name-2 Tab(Backward)");
    assert_eq!(focused(&rt), "edit/value/name-2(ring)");
}

#[test]
fn leaving_the_input_saves_and_leaves_focus_where_it_went() {
    let mut rt = editing(App::default());
    typed(&mut rt, "Ida");
    click(&mut rt, "edit/value/name-2");
    assert_eq!(rt.state.values[1], "Ida");
    assert_eq!(focused(&rt), BOB);
    assert_eq!(
        take(&mut rt),
        ["commit name-1 \"Ida\" FocusOut", "end name-1 FocusOut"]
    );

    // A press on blank space moves focus nowhere, so it goes back to the value.
    let mut rt = editing(App::default());
    typed(&mut rt, "Ida");
    rt.pointer_down(470.0, 410.0);
    rt.pointer_up(470.0, 410.0);
    settle(&mut rt);
    assert_eq!(rt.state.values[1], "Ida");
    assert_eq!(focused(&rt), ADA);
}

#[test]
fn a_refused_save_keeps_the_input_open_with_its_text_and_focus() {
    let mut rt = editing(App::default());
    clear(&mut rt);
    for (key, reason) in [(Key::Enter, "Enter"), (Key::Tab, "Tab")] {
        plain(&mut rt, key);
        assert_eq!(focused(&rt), "edit/input(ring)");
        assert_eq!(input(&rt).0, "");
        assert_eq!(
            take(&mut rt),
            [format!("commit name-1 \"\" {reason}(Forward)")]
        );
    }
    typed(&mut rt, "Al");
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.values[1], "Al");
    assert_eq!(focused(&rt), "edit/value/name-1(ring)");
}

#[test]
fn a_save_refused_on_leaving_doesnt_pull_focus_back() {
    let mut rt = editing(App::default());
    clear(&mut rt);
    click(&mut rt, TITLE);
    assert_eq!(take(&mut rt), ["commit name-1 \"\" FocusOut"]);
    assert_eq!(focused(&rt), TITLE);
    assert_eq!(input(&rt).0, "", "the input is still open");

    // Back in the input, the user goes on.
    focus(&mut rt, INPUT);
    typed(&mut rt, "Al");
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.values[1], "Al");
    assert_eq!(focused(&rt), "edit/value/name-1(ring)");
}

#[test]
fn focus_an_app_moves_as_it_refuses_stays_there() {
    let mut rt = editing(App {
        refusal_focuses: Some("before"),
        ..App::default()
    });
    clear(&mut rt);
    plain(&mut rt, Key::Enter);
    assert_eq!(focused(&rt), "before(ring)");
    assert!(has(&rt, INPUT));
    // Focus left the input, which asks again.
    let asked = ["Enter(Forward)", "FocusOut"].map(|reason| format!("commit name-1 \"\" {reason}"));
    assert_eq!(take(&mut rt), asked);
}

#[test]
fn starting_on_another_value_saves_the_open_one_or_drops_what_the_app_refuses() {
    // The input has focus, and the app's code starts another value.
    let start_bob = |s: &mut App, tx: &mut Tx| {
        let start = Start {
            reason: StartReason::Programmatic,
            text: Some("Copy".to_owned()),
        };
        assert!(editor().start(s, &Field::Name(2), start, tx));
    };
    let mut rt = editing(App::default());
    typed(&mut rt, "Ida");
    rt.update(start_bob);
    settle(&mut rt);
    assert_eq!(
        take(&mut rt),
        [
            "commit name-1 \"Ida\" FocusOut",
            "end name-1 FocusOut",
            "start name-2 Programmatic"
        ]
    );
    assert_eq!(input(&rt), ("Copy".to_owned(), (4, 4)));
    assert_eq!(focused(&rt).trim_end_matches("(ring)"), INPUT);

    // The input was left with text the app refused, and a key starts another value.
    let mut rt = editing(App::default());
    clear(&mut rt);
    click(&mut rt, BOB);
    take(&mut rt);
    plain(&mut rt, Key::Enter);
    assert_eq!(
        take(&mut rt),
        ["end name-1 Replaced", "start name-2 EditKey"]
    );
    assert_eq!(rt.state.values[1], "Ada");
    assert_eq!(input(&rt).0, "Bob");
    plain(&mut rt, Key::Escape);
    assert_eq!(focused(&rt), "edit/value/name-2(ring)");
}

#[test]
fn focus_goes_back_to_the_button_that_started() {
    // `rename` leaves the page while a value is being edited, and comes back after.
    for (button, text) in [("rename", "Ada"), ("rename-bob", "Bob")] {
        for end in [Key::Enter, Key::Escape] {
            let mut rt = at(App::default(), button);
            space(&mut rt);
            assert_eq!(input(&rt), (text.to_owned(), (0, 3)));
            typed(&mut rt, "Rob");
            plain(&mut rt, end);
            assert_eq!(focused(&rt), format!("{button}(ring)"));
        }
    }
}

#[test]
fn focus_goes_to_the_element_around_the_input_when_what_started_is_gone() {
    /// A row whose Rename button is in a menu that closed: `start` has focus only until then.
    fn menu_view(s: &App, cx: &mut Cx<App>) -> El {
        let edit = editor();
        let field = Field::Name(1);
        let row = row().label("Ada").size(300.0, 24.0);
        let row = match edit.input(s, cx, &field) {
            Some(input) => edit.value(s, cx, &field, row.child(input)),
            None => edit.value(s, cx, &field, row.child(text(s.values[1].clone()))),
        };
        let menu = button("menu-rename").on_press(|s: &mut App, tx: &mut Tx| {
            s.hidden = true;
            let start = Start::new(StartReason::Programmatic);
            editor().start(s, &Field::Name(1), start, tx);
        });
        let page = col().child(button("before")).child(row);
        match s.hidden {
            true => page,
            false => page.child(menu),
        }
    }
    for end in [Key::Enter, Key::Escape] {
        let mut rt = runtime_over(App::default(), menu_view);
        focus(&mut rt, "menu-rename");
        space(&mut rt);
        assert!(!has(&rt, "menu-rename"));
        typed(&mut rt, "Ida");
        plain(&mut rt, end);
        assert_eq!(focused(&rt), "edit/value/name-1(ring)");
    }
}

#[test]
fn an_element_can_hold_its_input() {
    let mut rt = editing(App {
        holds_input: true,
        ..App::default()
    });
    let held = node(&rt, ADA);
    assert_eq!(held["children"][0]["key"], INPUT);
    assert_eq!(held["description"], json!(null));
    assert_eq!(held["customActions"], json!(null));
    typed(&mut rt, "Ida");
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.values[1], "Ida");
    assert_eq!(focused(&rt), "edit/value/name-1(ring)");
}

#[test]
fn a_removed_input_saves_its_text() {
    let mut rt = editing(App::default());
    typed(&mut rt, "Ida");
    rt.update(|s, _| s.hidden = true);
    settle(&mut rt);
    assert_eq!(rt.state.values[1], "Ida");
    assert_eq!(rt.state.edit.model().editing(), None);
}

#[test]
fn the_apps_buttons_save_and_cancel() {
    let mut rt = editing(App::default());
    typed(&mut rt, "Ida");
    click(&mut rt, "cancel");
    assert_eq!(rt.state.values[1], "Ada");
    assert_eq!(take(&mut rt), ["end name-1 Cancelled"]);
    assert_eq!(focused(&rt), ADA);

    plain(&mut rt, Key::Enter);
    typed(&mut rt, "Ida");
    click(&mut rt, "save");
    assert_eq!(rt.state.values[1], "Ida");
    assert_eq!(focused(&rt), ADA);

    // A refused save puts focus in the input from wherever it is.
    plain(&mut rt, Key::Enter);
    clear(&mut rt);
    focus(&mut rt, "before");
    take(&mut rt);
    click(&mut rt, "save");
    assert_eq!(
        take(&mut rt),
        ["commit name-1 \"\" Programmatic", "ended false"]
    );
    assert_eq!(focused(&rt), INPUT);
}

#[test]
fn a_value_that_cant_be_edited_leaves_every_key_to_the_app() {
    let locked = App {
        locked: Some(Field::Name(1)),
        ..App::default()
    };
    let mut rt = runtime(locked);
    let shown = node(&rt, ADA);
    assert_eq!(shown["description"], json!(null));
    assert_eq!(shown["customActions"], json!(null));
    assert_eq!(node(&rt, BOB)["description"], "Press Enter to edit");
    double_click(&mut rt, ADA);
    rt.update(|s, tx| {
        let start = Start::new(StartReason::Programmatic);
        assert!(!editor().start(s, &Field::Name(1), start, tx));
    });
    assert_eq!(take(&mut rt), Vec::<String>::new());
}

#[test]
fn several_lines_take_shift_enter_as_a_new_line() {
    let mut rt = editing(App {
        multiline: true,
        ..App::default()
    });
    assert_eq!(node(&rt, INPUT)["role"], "multiline-text-input");
    typed(&mut rt, "Ada");
    key(&mut rt, Key::Enter, SHIFT);
    typed(&mut rt, "Lovelace");
    assert_eq!(take(&mut rt), Vec::<String>::new());
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.values[1], "Ada\nLovelace");
}

#[test]
fn keys_an_input_method_composes_with_are_left_alone() {
    let composing = || {
        let mut rt = editing(App::default());
        rt.ime(Ime::Preedit("東京".into(), None, Vec::new()));
        rt.frame(FRAME);
        rt
    };
    let mut rt = composing();
    for key in [Key::Enter, Key::Escape] {
        plain(&mut rt, key);
        assert_eq!(rt.state.edit.model().editing(), Some(&Field::Name(1)));
        assert_eq!(take(&mut rt), Vec::<String>::new());
    }
    rt.ime(Ime::Commit("東京".into()));
    rt.frame(FRAME);
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.values[1], "東京");

    // Rune's own Tab then leaves the field, which takes in the composition and saves it.
    let mut rt = composing();
    plain(&mut rt, Key::Tab);
    assert_eq!(
        take(&mut rt),
        ["commit name-1 \"東京\" FocusOut", "end name-1 FocusOut"]
    );
}

#[test]
fn a_screen_reader_hears_the_elements_own_role_and_name_how_to_edit_and_a_named_input() {
    let mut rt = runtime(App::default());
    for (key, role, name) in [(TITLE, "heading", "Crew"), (ADA, "list-item", "Ada")] {
        let shown = node(&rt, key);
        assert_eq!(
            (&shown["role"], &shown["name"]),
            (&json!(role), &json!(name))
        );
        assert_eq!(shown["description"], "Press Enter to edit");
        assert_eq!(shown["customActions"][0]["description"], "Edit");
    }
    let id = node(&rt, ADA)["customActions"][0]["id"].as_i64().unwrap();
    let data = ActionData::CustomAction(i32::try_from(id).unwrap());
    assert!(rt.accessibility_action(ADA, Ak::CustomAction, Some(data)));
    settle(&mut rt);
    assert_eq!(take(&mut rt), ["start name-1 EditKey"]);
    let field = node(&rt, INPUT);
    assert_eq!(
        (&field["role"], &field["name"], &field["value"]),
        (&json!("text-input"), &json!("Name 1"), &json!("Ada"))
    );
    assert_eq!(focused(&rt).trim_end_matches("(ring)"), INPUT);
    plain(&mut rt, Key::Escape);
    assert_eq!(focused(&rt), "edit/value/name-1(ring)");
}

/// The host that keeps focus: its own listener moves the active value.
fn host_editor() -> InlineEdit<App, Field> {
    editor()
        .focus_return(|_| "host".to_owned())
        .on_end(|s: &mut App, field, reason, _| {
            let (EndReason::Enter(way) | EndReason::Tab(way)) = reason else {
                return;
            };
            let at = index(*field);
            s.active = match way {
                Direction::Forward => (at + 1).min(2),
                Direction::Backward => at.saturating_sub(1),
            };
            s.log.push(format!("active {}", s.active));
        })
}

fn host_view(s: &App, cx: &mut Cx<App>) -> El {
    let edit = host_editor();
    let cells = FIELDS.map(|field| {
        let cell = el()
            .key(format!("cell-{field}"))
            .role("gridcell")
            .size(100.0, 24.0);
        match edit.input(s, cx, &field) {
            Some(input) => cell.child(input),
            None => {
                let start = move |s: &mut App, tx: &mut Tx| {
                    host_editor().start(s, &field, Start::new(StartReason::DoubleClick), tx);
                };
                cell.child(text(s.values[index(field)].clone()))
                    .on_double_press(start)
            }
        }
    });
    let host = row()
        .key("host")
        .role("grid")
        .label("Values")
        .focusable(true)
        .children(cells)
        .on_key(|s: &mut App, ev: &KeyEvent, tx: &mut Tx| {
            let active = FIELDS[s.active];
            let took = host_editor().on_shown_key(s, &active, ev, tx);
            s.log.push(format!("took {took}"));
            took
        });
    col()
        .child(button("before"))
        .child(host)
        .child(button("after"))
}

#[test]
fn a_host_that_keeps_focus_starts_places_the_input_and_moves_on() {
    let mut rt = runtime_over(
        App {
            active: 1,
            ..App::default()
        },
        host_view,
    );
    focus(&mut rt, "host");
    space(&mut rt);
    assert_eq!(take(&mut rt), ["took false"]);
    typed(&mut rt, "I");
    assert_eq!(take(&mut rt), ["start name-1 Typed", "took true"]);
    assert_eq!(host_editor().editing(&rt.state), Some(&Field::Name(1)));
    assert_eq!(node(&rt, "cell-name-1")["children"][0]["key"], INPUT);
    assert_eq!(node(&rt, INPUT)["name"], "Name 1");

    typed(&mut rt, "da");
    plain(&mut rt, Key::Enter);
    assert_eq!(
        take(&mut rt),
        [
            "commit name-1 \"Ida\" Enter(Forward)",
            "end name-1 Enter(Forward)",
            "active 2"
        ]
    );
    assert_eq!(focused(&rt), "host(ring)");

    plain(&mut rt, Key::Function(2));
    key(&mut rt, Key::Enter, SHIFT);
    assert_eq!(
        (rt.state.active, focused(&rt)),
        (1, "host(ring)".to_owned())
    );
    plain(&mut rt, Key::Enter);
    key(&mut rt, Key::Tab, SHIFT);
    assert_eq!(
        (rt.state.active, focused(&rt)),
        (0, "host(ring)".to_owned())
    );

    take(&mut rt);
    double_click(&mut rt, "cell-name-2");
    assert_eq!(take(&mut rt), ["start name-2 DoubleClick"]);
    plain(&mut rt, Key::Escape);
    assert_eq!(focused(&rt), "host(ring)");
    assert_eq!(rt.state.active, 0, "an Escape moves nothing");
}

#[test]
fn a_start_from_code_goes_back_to_the_hosts_target_not_to_the_button() {
    let mut rt = runtime_over(App::default(), host_view);
    focus(&mut rt, "after");
    rt.update(|s, tx| {
        let start = Start::new(StartReason::Programmatic);
        assert!(host_editor().start(s, &Field::Title, start, tx));
    });
    settle(&mut rt);
    plain(&mut rt, Key::Escape);
    assert_eq!(focused(&rt), "host(ring)");
}

#[test]
fn a_save_from_code_takes_in_what_an_input_method_composes() {
    let composing = |reason| {
        let mut rt = editing(App::default());
        rt.ime(Ime::Preedit("東京".into(), None, Vec::new()));
        rt.frame(FRAME);
        rt.update(move |s, tx| assert!(editor().end(s, reason, tx)));
        settle(&mut rt);
        assert_eq!(focused(&rt).trim_end_matches("(ring)"), ADA);
        rt
    };
    let rt = composing(EndReason::Programmatic);
    assert_eq!(rt.state.values[1], "東京");
    let mut rt = composing(EndReason::Cancelled);
    assert_eq!(rt.state.values[1], "Ada");
    assert_eq!(take(&mut rt), ["end name-1 Cancelled"]);
}

/// Ada's name, in one of two places.
fn moving_view(s: &App, cx: &mut Cx<App>) -> El {
    let place = if s.holds_input { "compact" } else { "wide" };
    let name = editor().input(s, cx, &Field::Name(1));
    let name = name.unwrap_or_else(|| value(s, cx, Field::Name(1)));
    col()
        .size(480.0, 420.0)
        .child(button("before"))
        .child(col().key(place).child(name))
}

#[test]
fn an_input_drawn_elsewhere_with_focus_goes_on_editing() {
    let mut rt = runtime_over(App::default(), moving_view);
    focus(&mut rt, ADA);
    plain(&mut rt, Key::Enter);
    typed(&mut rt, "Ida");
    take(&mut rt);
    rt.update(|s, tx| {
        s.holds_input = true;
        tx.focus(INPUT, true);
    });
    settle(&mut rt);
    assert_eq!(take(&mut rt), Vec::<String>::new());
    assert_eq!(focused(&rt), "edit/input(ring)");
    assert_eq!(input(&rt).0, "Ida");
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.values[1], "Ida");
}

#[test]
fn focus_a_listener_returns_or_moves_wins_over_the_adapters_return() {
    let asks: [fn(&mut Tx); 2] = [
        |tx| tx.return_focus("before", true),
        |tx| tx.focus("before", true),
    ];
    for ask in asks {
        let mut rt = editing(App::default());
        rt.update(move |s, tx| {
            let edit = editor().on_end(move |_, _, _, tx| ask(tx));
            assert!(edit.end(s, EndReason::Programmatic, tx));
        });
        settle(&mut rt);
        assert_eq!(focused(&rt), "before(ring)");
    }
}

#[test]
fn an_edit_a_listener_starts_keeps_focus_in_its_input() {
    let mut rt = editing(App::default());
    rt.update(|s, tx| {
        let edit = editor().on_end(|s, _, _, tx| {
            let start = Start::new(StartReason::Programmatic);
            assert!(editor().start(s, &Field::Name(2), start, tx));
        });
        assert!(edit.end(s, EndReason::Programmatic, tx));
    });
    settle(&mut rt);
    assert_eq!(input(&rt).0, "Bob");
    assert_eq!(focused(&rt).trim_end_matches("(ring)"), INPUT);
}

#[test]
fn tab_then_typing_in_one_frame_edits_the_hosts_next_value() {
    let mut rt = runtime_over(
        App {
            active: 1,
            ..App::default()
        },
        host_view,
    );
    focus(&mut rt, "host");
    typed(&mut rt, "Ida");
    take(&mut rt);
    for key in [
        Key::Tab,
        Key::Text("R".into()),
        Key::Text("ob".into()),
        Key::Enter,
    ] {
        rt.key(KeyEvent {
            key,
            mods: Mods::default(),
        });
    }
    rt.frame(FRAME);
    settle(&mut rt);

    assert_eq!(rt.state.values[1], "Ida");
    assert_eq!(rt.state.values[2], "Rob");
    assert_eq!(focused(&rt), "host(ring)");
    assert_eq!(
        take(&mut rt),
        [
            "commit name-1 \"Ida\" Tab(Forward)",
            "end name-1 Tab(Forward)",
            "active 2",
            "start name-2 Typed",
            "took true",
            "commit name-2 \"Rob\" Enter(Forward)",
            "end name-2 Enter(Forward)",
            "active 2",
        ]
    );
}

#[test]
fn a_window_that_loses_focus_keeps_the_input_and_its_text() {
    let mut rt = editing(App::default());
    typed(&mut rt, "Ida");
    rt.window_focus(false);
    settle(&mut rt);
    assert_eq!(input(&rt).0, "Ida");
    assert_eq!(rt.state.values[1], "Ada");
    assert!(take(&mut rt).is_empty());

    rt.window_focus(true);
    settle(&mut rt);
    plain(&mut rt, Key::Enter);
    assert_eq!(rt.state.values[1], "Ida");
}

#[test]
fn untouched_text_doesnt_overwrite_a_value_the_app_changed() {
    let mut rt = editing(App::default());
    rt.update(|s, _| s.values[1] = "Adele".to_owned());
    settle(&mut rt);
    plain(&mut rt, Key::Enter);

    assert_eq!(rt.state.values[1], "Adele");
    assert_eq!(take(&mut rt), ["end name-1 Enter(Forward)"]);
    assert_eq!(focused(&rt), "edit/value/name-1(ring)");
}
