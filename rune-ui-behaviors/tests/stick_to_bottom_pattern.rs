use rune::{Cx, El, Env, Runtime, col, el, row, text};
use rune_ui_behaviors::testing::{Pattern, PatternError, StickToBottomPattern, check_pattern};
use rune_ui_behaviors::ui_behaviors::stick_to_bottom::Options;
use rune_ui_behaviors::{StickToBottom, StickToBottomState, lens};

struct App {
    lines: Vec<String>,
    added: usize,
    older: usize,
    log: StickToBottomState,
    shows_jump: bool,
    prepends: bool,
    trims: bool,
}

fn stick() -> StickToBottom<App> {
    StickToBottom::new("log", lens!(App => log))
}

fn button(key: &'static str, name: &'static str, press: fn(&mut App)) -> El {
    el().key(key)
        .role("button")
        .label(name)
        .focusable(true)
        .size(80.0, 24.0)
        .on_press(press)
}

fn add(s: &mut App) {
    s.added += 1;
    s.lines.push(format!("line {}", s.added));
}

fn add_older(s: &mut App) {
    if s.prepends {
        stick().prepend(s);
    }
    s.older += 3;
    let older = s.older;
    s.lines
        .splice(0..0, (0..3).map(|i| format!("older {}", older - i)));
}

fn trim(s: &mut App) {
    if s.trims {
        s.lines.drain(0..2);
    }
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let lines: Vec<El> = s
        .lines
        .iter()
        .map(|line| text(line.clone()).key(line.clone()).w_full().h(20.0))
        .collect();
    let parts = stick().view(
        s,
        cx,
        col().w(300.0).h(150.0),
        col().w_full().children(lines),
        "Output",
        "Jump to latest",
    );
    col()
        .w_full()
        .h_full()
        .child(
            row()
                .child(button("add", "Add line", add))
                .child(button("trim", "Drop oldest", trim))
                .child(button("older", "Load older", add_older)),
        )
        .child(parts.log)
        .children(parts.jump.filter(|_| s.shows_jump))
}

fn check(threshold: f64, shows_jump: bool, prepends: bool) -> Result<usize, PatternError> {
    check_trimming(threshold, shows_jump, prepends, true)
}

fn check_trimming(
    threshold: f64,
    shows_jump: bool,
    prepends: bool,
    trims: bool,
) -> Result<usize, PatternError> {
    let app = App {
        lines: (1..=20).map(|n| format!("line {n}")).collect(),
        added: 20,
        older: 0,
        log: StickToBottomState::new(Options {
            threshold,
            initial: true,
        }),
        shows_jump,
        prepends,
        trims,
    };
    let mut rt = Runtime::new(app, view, (400.0, 320.0), Env::default());
    rt.frame(0.0);
    let pattern = Pattern::StickToBottom(Box::new(StickToBottomPattern {
        log_key: "log".into(),
        name: "Output".into(),
        jump_key: "log/jump".into(),
        jump_name: "Jump to latest".into(),
        threshold: threshold as f32,
        before_key: "older".into(),
        append_key: "add".into(),
        older_key: "older".into(),
        trim_key: "trim".into(),
    }));
    check_pattern(&mut rt, pattern).map(|report| report.assertions)
}

#[test]
fn a_log_with_vercels_build_log_threshold_passes() {
    let passed = check(24.0, true, true).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(passed > 100, "{passed}");
}

#[test]
fn a_log_with_vercels_chat_threshold_passes() {
    let passed = check(48.0, true, true).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(passed > 100, "{passed}");
}

#[test]
fn a_log_that_never_mounts_its_jump_button_fails_where_it_should_show() {
    let Err(PatternError::Assertion { step, .. }) = check(24.0, false, true) else {
        panic!("passed");
    };
    assert!(step.starts_with("Up on the log: a jump button"), "{step}");
}

#[test]
fn a_log_whose_older_lines_skip_prepend_fails_at_its_very_top() {
    let Err(PatternError::Assertion { step, .. }) = check(24.0, true, false) else {
        panic!("passed");
    };
    assert_eq!(
        step,
        "older lines above while at the top: older 1 stays where it was"
    );
}

#[test]
fn a_log_whose_trim_removes_nothing_fails_at_the_removal() {
    let Err(PatternError::Assertion { step, .. }) = check_trimming(24.0, true, true, false) else {
        panic!("passed");
    };
    assert_eq!(step, "lines removed above: a line is gone");
}
