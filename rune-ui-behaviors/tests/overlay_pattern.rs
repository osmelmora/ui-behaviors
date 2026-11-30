mod common;

use common::drive::button;
use common::{FRUIT, Fruit};
use rune::{
    Cx, El, Env, HasPopup, Key, KeyEvent, Mods, Runtime, TextEdit, TextStyle, Transition, Tx, col,
    el, row, text, text_input,
};
use rune_ui_behaviors::testing::{
    DialogPattern, ExpectedOption, MissingSemantics, OverlayFixture, Pattern, PatternError,
    PatternReport, PopoverPattern, SelectInDialogPattern, TooltipPattern, check_pattern,
};
use rune_ui_behaviors::{
    Dialog, Layer, PartKey, Popover, Select as RuneSelect, Tooltip, Window, lens, window,
};
use ui_behaviors::overlay::PopupId;
use ui_behaviors::popup::{CloseReason, Input};
use ui_behaviors::{Overlays, Select};

const WINDOW: Window<App> = window!(App => overlays);
const KEEP: PartKey = PartKey("keep");

#[derive(Clone, Copy, PartialEq)]
enum Shows {
    Popover,
    Dialog,
    AlertDialog,
    Tooltips,
    SelectInDialog,
}

/// A wrong dialog, for the checker to fail.
#[derive(Clone, Copy, PartialEq)]
enum Break {
    Nothing,
    /// After Done closes it, the trigger says it opens a menu, until the dialog opens again.
    MenuAfterDone,
    /// Only the first open is described as the fixture says.
    DescribedOnce,
}

struct App {
    overlays: Overlays,
    shows: Shows,
    fruits: Vec<Fruit>,
    fruit: Select<&'static str>,
    name: TextEdit,
    mail: TextEdit,
    locked: bool,
    outside: usize,
    kept: usize,
    breaks: Break,
    was_open: bool,
    opens: usize,
    closed_by_done: bool,
}

fn counter(key: &str, count: usize) -> El {
    el().key(key)
        .role("button")
        .label(count.to_string())
        .focusable(true)
        .size(120.0, 24.0)
}

fn field(key: &str, edit: &TextEdit) -> El {
    text_input(edit, TextStyle::new(14.0, 400.0))
        .key(key)
        .label(key)
        .size(160.0, 24.0)
        .single_line()
}

fn settings(alert: bool) -> Dialog<App> {
    let dialog = if alert {
        Dialog::alert("settings", WINDOW, KEEP)
    } else {
        Dialog::new("settings", WINDOW)
    };
    dialog
        .transition(Transition::none())
        .surface(|_| col().size(240.0, 200.0))
        .dismissible(|s: &App| !s.locked)
}

fn close_settings(s: &mut App, tx: &mut Tx) {
    s.closed_by_done = true;
    let alert = s.shows == Shows::AlertDialog;
    settings(alert).dispatch(s, Input::Close(CloseReason::Programmatic), tx);
}

fn fruit() -> RuneSelect<App, Vec<Fruit>> {
    RuneSelect::new("fruit", WINDOW, lens!(App => fruits, fruit)).transition(Transition::none())
}

fn tip(words: &'static str) -> Tooltip<App> {
    Tooltip::new(WINDOW)
        .transition(Transition::none())
        .content(move |_| col().size(140.0, 20.0).child(text(words)))
}

fn popover(s: &App, cx: &mut Cx<App>, layer: &mut Layer<App>) -> El {
    Popover::new("filters", WINDOW)
        .transition(Transition::none())
        .surface(|_| col().size(200.0, 160.0))
        .view(s, cx, "Filters", layer, |s, _, inner| {
            col()
                .child(button(&inner.key("first")))
                .child(inner.field(field("name", &s.name).on_edit(|s: &mut App| &mut s.name)))
                .child(inner.field(field("mail", &s.mail).on_edit(|s: &mut App| &mut s.mail)))
                .child(button("apply"))
                .child(button(&inner.key("last")))
        })
}

fn dialog(s: &App, cx: &mut Cx<App>, layer: &mut Layer<App>) -> El {
    let alert = s.shows == Shows::AlertDialog;
    let trigger = settings(alert).view(s, cx, "Settings", layer, move |s, cx, inner| {
        let words = match s.breaks == Break::DescribedOnce && s.opens > 1 {
            true => "Something else.",
            false => "Changes apply at once.",
        };
        let body = col()
            .child(inner.title(text("Settings")))
            .child(inner.description(text(words)));
        let lock = button("lock").on_press(|s: &mut App| s.locked = !s.locked);
        match s.shows {
            Shows::SelectInDialog => body
                .child(fruit().view(s, cx, "Fruit", inner))
                .child(button("apply")),
            Shows::AlertDialog => body
                .child(button("delete"))
                .child(lock)
                .child(inner.cancel(KEEP, button("keep").on_press_tx(close_settings))),
            _ => body
                .child(button("first"))
                .child(lock)
                .child(button("done").on_press_tx(close_settings)),
        }
    });
    match s.breaks == Break::MenuAfterDone && s.closed_by_done {
        true => trigger.has_popup(HasPopup::Menu),
        false => trigger,
    }
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let mut layer = Layer::new(WINDOW, s);
    let widget = match s.shows {
        Shows::Popover => popover(s, cx, &mut layer),
        Shows::Tooltips => row()
            .gap(20.0)
            .child(tip("Saves the file").view_without_press(s, &mut layer, "save", button("Save")))
            .child(tip("Opens a file").view_without_press(s, &mut layer, "open", button("Open"))),
        Shows::Dialog | Shows::AlertDialog | Shows::SelectInDialog => dialog(s, cx, &mut layer),
    };
    let unkeyed = el()
        .role("button")
        .label("unkeyed")
        .focusable(true)
        .size(120.0, 24.0);
    let kept = counter("kept", s.kept)
        .focusable(false)
        .preserve_focus_on_press(true)
        .on_press(|s: &mut App| s.kept += 1);
    let page = col()
        .child(counter("outside", s.outside).on_press(|s: &mut App| s.outside += 1))
        .child(el().key("unkeyed-box").child(unkeyed))
        .child(kept)
        .child(el().key("away").size(120.0, 40.0))
        .child(button("before"))
        .child(widget)
        .child(button("after"));
    layer
        .mount(page)
        .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
}

fn app_key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if WINDOW.on_key(s, ev, tx) {
        return true;
    }
    let closes = ev.key == Key::Text("k".into()) && ev.mods.ctrl;
    if closes {
        close_settings(s, tx);
    }
    closes
}

fn runtime(shows: Shows) -> Runtime<App> {
    breaking(shows, Break::Nothing)
}

fn breaking(shows: Shows, breaks: Break) -> Runtime<App> {
    let app = App {
        overlays: Overlays::new(),
        shows,
        fruits: FRUIT.map(|(name, enabled)| Fruit { name, enabled }).into(),
        fruit: Select::new(Some("Banana")),
        name: TextEdit::default(),
        mail: TextEdit::default(),
        locked: false,
        outside: 0,
        kept: 0,
        breaks,
        was_open: false,
        opens: 0,
        closed_by_done: false,
    };
    let mut rt = Runtime::new(app, view, (480.0, 480.0), Env::default());
    rt.poll = Some(|s: &mut App, now, tx| {
        let changed = WINDOW.poll(s, now, tx);
        let open = s.overlays.is_open(PopupId("settings"));
        let opened = open && !s.was_open;
        if opened {
            s.opens += 1;
            s.closed_by_done = false;
        }
        s.was_open = open;
        changed || opened
    });
    rt.on_key = Some(app_key);
    rt.set_full_keyboard_access(true);
    rt.frame(0.0);
    rt
}

fn fixture(trigger: &str, name: &str) -> OverlayFixture {
    OverlayFixture {
        trigger_key: trigger.into(),
        before_key: "before".into(),
        after_key: "after".into(),
        name: name.into(),
        outside_key: "outside".into(),
    }
}

fn unsupported(result: Result<PatternReport, PatternError>) -> PatternReport {
    match result {
        Err(PatternError::UnsupportedSemantics(report)) => report,
        other => panic!("expected every check to pass and semantics to be missing: {other:?}"),
    }
}

fn missing(report: &PatternReport) -> Vec<(Option<&str>, MissingSemantics)> {
    report
        .unsupported
        .iter()
        .map(|p| (p.node_key.as_deref(), p.semantics))
        .collect()
}

#[test]
fn popover_passes_the_popover_pattern() {
    let mut rt = runtime(Shows::Popover);
    let pattern = PopoverPattern {
        fixture: fixture("filters", "Filters"),
        stops: ["filters/first", "name", "mail", "apply", "filters/last"]
            .map(String::from)
            .into(),
        app_keyed_stop: "apply".into(),
        unkeyed_outside_box: "unkeyed-box".into(),
        keeps_focus_key: "kept".into(),
    };
    let report = match check_pattern(&mut rt, Pattern::Popover(pattern)) {
        Ok(report) => report,
        other => panic!("expected a full pass: {other:?}"),
    };
    assert!(report.assertions > 100, "{} assertions", report.assertions);
}

fn dialog_pattern(initial_focus: &str, stops: [&str; 3], close_key: &str) -> DialogPattern {
    DialogPattern {
        fixture: fixture("settings", "Settings"),
        title: "Settings".into(),
        description: Some("Changes apply at once.".into()),
        initial_focus: initial_focus.into(),
        stops: stops.map(String::from).into(),
        close_key: close_key.into(),
        refuse_toggle: Some("lock".into()),
    }
}

fn passes(result: Result<PatternReport, PatternError>) -> PatternReport {
    match result {
        Ok(report) => report,
        other => panic!("expected a full pass: {other:?}"),
    }
}

#[test]
fn dialog_passes_the_dialog_pattern() {
    let mut rt = runtime(Shows::Dialog);
    let pattern = dialog_pattern("first", ["first", "lock", "done"], "done");
    let report = passes(check_pattern(&mut rt, Pattern::Dialog(pattern)));
    assert!(report.assertions > 50, "{} assertions", report.assertions);
}

#[test]
fn alert_dialog_passes_the_alert_dialog_pattern() {
    let mut rt = runtime(Shows::AlertDialog);
    let pattern = dialog_pattern(
        "settings/keep",
        ["delete", "lock", "settings/keep"],
        "settings/keep",
    );
    let report = passes(check_pattern(&mut rt, Pattern::AlertDialog(pattern)));
    assert!(report.assertions > 50, "{} assertions", report.assertions);
}

fn fails_at(result: Result<PatternReport, PatternError>, at: &str) {
    assert!(
        matches!(&result, Err(PatternError::Assertion { step, .. }) if step == at),
        "{result:?}"
    );
}

#[test]
fn the_dialog_check_reads_the_trigger_after_every_close() {
    let mut rt = breaking(Shows::Dialog, Break::MenuAfterDone);
    let pattern = dialog_pattern("first", ["first", "lock", "done"], "done");
    let result = check_pattern(&mut rt, Pattern::Dialog(pattern));
    fails_at(result, "the close button: hasPopup");
}

#[test]
fn the_dialog_check_reads_the_dialog_on_every_open() {
    let mut rt = breaking(Shows::Dialog, Break::DescribedOnce);
    let pattern = dialog_pattern("first", ["first", "lock", "done"], "done");
    let result = check_pattern(&mut rt, Pattern::Dialog(pattern));
    fails_at(
        result,
        "reopen after a press outside: described by its description",
    );
}

#[test]
fn a_dialog_does_not_pass_as_an_alert_dialog() {
    let mut rt = runtime(Shows::Dialog);
    let pattern = dialog_pattern("first", ["first", "lock", "done"], "done");
    let result = check_pattern(&mut rt, Pattern::AlertDialog(pattern));
    assert!(
        matches!(result, Err(PatternError::Assertion { .. })),
        "{result:?}"
    );
}

#[test]
fn tooltip_passes_the_tooltip_pattern() {
    let mut rt = runtime(Shows::Tooltips);
    let pattern = TooltipPattern {
        trigger_key: "save".into(),
        second_trigger_key: "open".into(),
        before_key: "before".into(),
        away_key: "away".into(),
        text: "Saves the file".into(),
        second_text: "Opens a file".into(),
        delay: 0.6,
        warm_for: 0.4,
        leave_grace: 0.1,
    };
    let report = unsupported(check_pattern(&mut rt, Pattern::Tooltip(pattern)));
    assert_eq!(
        missing(&report),
        [(Some("save"), MissingSemantics::TooltipReadOnce)],
        "pinned: unverified, not known to be missing"
    );
    assert!(report.assertions > 50, "{} assertions", report.assertions);
}

#[test]
fn a_select_in_a_dialog_passes_the_nesting_pattern() {
    let mut rt = runtime(Shows::SelectInDialog);
    let pattern = SelectInDialogPattern {
        dialog: fixture("settings", "Settings"),
        title: "Settings".into(),
        select_key: "fruit".into(),
        select_name: "Fruit".into(),
        options: FRUIT
            .map(|(name, enabled)| ExpectedOption {
                name: name.into(),
                enabled,
                group: None,
            })
            .into(),
        after_select_key: "apply".into(),
        close_dialog_key: Key::Text("k".into()),
        close_dialog_mods: Mods {
            ctrl: true,
            ..Mods::default()
        },
    };
    let report = match check_pattern(&mut rt, Pattern::SelectInDialog(pattern)) {
        Ok(report) => report,
        other => panic!("expected a full pass: {other:?}"),
    };
    assert!(report.assertions > 30, "{} assertions", report.assertions);
}
