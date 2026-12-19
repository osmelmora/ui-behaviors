use rune::{Cx, Drag, El, Env, KeyEvent, Runtime, Tx, col, el, row};
use rune_ui_behaviors::testing::{
    ExpectedHandle, ExpectedOrientation, ExpectedPane, Pattern, PatternError, SplitterPattern,
    check_pattern,
};
use rune_ui_behaviors::{Splitter, SplitterState, lens};
use ui_behaviors::splitter::Panel;
use ui_behaviors::{LayoutDirection, Orientation, Splitter as Model};

#[derive(Clone)]
struct Pane {
    name: &'static str,
    initial: f64,
    min: f64,
    max: f64,
    collapsed: Option<f64>,
}

const fn pane(name: &'static str, initial: f64, min: f64, max: f64) -> Pane {
    Pane {
        name,
        initial,
        min,
        max,
        collapsed: None,
    }
}

#[derive(Clone)]
struct Config {
    panes: Vec<Pane>,
    vertical: bool,
    rtl: bool,
    disabled: bool,
}

fn three() -> Config {
    Config {
        panes: vec![
            Pane {
                collapsed: Some(0.0),
                ..pane("Sidebar", 25.0, 10.0, 100.0)
            },
            pane("Main", 50.0, 20.0, 100.0),
            pane("Preview", 25.0, 0.0, 40.0),
        ],
        vertical: false,
        rtl: false,
        disabled: false,
    }
}

struct App {
    split: SplitterState,
    config: Config,
    bare_separator: bool,
    changes: usize,
    commits: usize,
}

fn words(value: f64) -> String {
    format!("{value:.0} percent")
}

fn handle_name(i: usize) -> String {
    format!("Resize pane {}", i + 1)
}

fn splitter() -> Splitter<App> {
    Splitter::new("split", lens!(App => split))
        .handle_label(|_, h| handle_name(h.index))
        .value_text(|_, h| words(h.value))
        .on_change(|s: &mut App, _, _| s.changes += 1)
        .on_commit(|s: &mut App, _, _| s.commits += 1)
}

fn stop(key: &'static str) -> El {
    el().key(key)
        .size(40.0, 20.0)
        .label(key)
        .focusable(true)
        .on_key(|_: &mut App, _: &KeyEvent, _: &mut Tx| false)
}

fn count(key: &'static str, n: usize) -> El {
    el().key(key)
        .role("status")
        .label(n.to_string())
        .size(40.0, 24.0)
}

fn bare_separator(s: &App) -> El {
    let mut group = row().key("split");
    for (i, p) in s.config.panes.iter().enumerate() {
        group = group.child(
            el().key(format!("split/panel/{i}"))
                .grow(p.initial as f32)
                .label(p.name),
        );
        if i + 1 < s.config.panes.len() {
            group = group.child(
                el().key(format!("split/handle/{i}"))
                    .w(8.0)
                    .role("separator")
                    .label(handle_name(i))
                    .focusable(true)
                    .on_key(|_: &mut App, _: &KeyEvent, _: &mut Tx| true)
                    .on_drag(|_: &mut App, _: &mut Drag, _: &mut Tx| {}),
            );
        }
    }
    group
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let dir = if s.config.rtl {
        LayoutDirection::RightToLeft
    } else {
        LayoutDirection::LeftToRight
    };
    let group = if s.bare_separator {
        bare_separator(s)
    } else {
        let panels = s.config.panes.iter().map(|p| el().label(p.name)).collect();
        splitter().view(s, cx, dir, panels)
    };
    let group = if s.config.vertical {
        group.size(200.0, 416.0)
    } else {
        group.size(616.0, 200.0)
    };
    col()
        .size(700.0, 700.0)
        .child(stop("before"))
        .child(group)
        .child(stop("after"))
        .child(count("changes", s.changes))
        .child(count("commits", s.commits))
}

fn model(c: &Config) -> Model {
    let panels = c.panes.iter().map(|p| {
        let panel = Panel::new(p.min, p.max).unwrap();
        match p.collapsed {
            Some(size) => panel.collapsible(size).unwrap(),
            None => panel,
        }
    });
    let orientation = if c.vertical {
        Orientation::Vertical
    } else {
        Orientation::Horizontal
    };
    Model::new(panels, c.panes.iter().map(|p| p.initial))
        .unwrap()
        .with_orientation(orientation)
}

fn run(config: Config, bare_separator: bool) -> Runtime<App> {
    let disabled = config.disabled;
    let app = App {
        split: SplitterState::new(model(&config)),
        config,
        bare_separator,
        changes: 0,
        commits: 0,
    };
    let mut rt = Runtime::new(app, view, (700.0, 700.0), Env::default());
    rt.frame(0.0);
    if disabled {
        rt.update(|s, tx| splitter().set_disabled(s, true, tx));
    }
    for _ in 0..3 {
        rt.frame(1.0 / 60.0);
    }
    rt
}

fn pattern(c: &Config) -> Pattern {
    Pattern::Splitter(Box::new(SplitterPattern {
        before_key: "before".into(),
        after_key: "after".into(),
        panes: c
            .panes
            .iter()
            .enumerate()
            .map(|(i, p)| ExpectedPane {
                key: format!("split/panel/{i}"),
                initial: p.initial,
                min: p.min,
                max: p.max,
                collapsed: p.collapsed,
            })
            .collect(),
        handles: (0..c.panes.len() - 1)
            .map(|i| ExpectedHandle {
                key: format!("split/handle/{i}"),
                name: handle_name(i),
            })
            .collect(),
        step: 1.0,
        large_step: 10.0,
        orientation: if c.vertical {
            ExpectedOrientation::Vertical
        } else {
            ExpectedOrientation::Horizontal
        },
        rtl: c.rtl,
        disabled: c.disabled,
        value_text: words,
        changes_key: "changes".into(),
        commits_key: "commits".into(),
    }))
}

fn check(config: Config) -> Result<usize, PatternError> {
    let mut rt = run(config.clone(), false);
    check_pattern(&mut rt, pattern(&config)).map(|report| report.assertions)
}

#[test]
fn three_panes_left_to_right_pass() {
    let assertions = check(three()).unwrap();
    assert!(assertions > 400, "{assertions} assertions");
}

#[test]
fn three_panes_right_to_left_pass() {
    check(Config {
        rtl: true,
        ..three()
    })
    .unwrap();
}

#[test]
fn two_stacked_panes_pass_whichever_way_the_window_runs() {
    for rtl in [false, true] {
        check(Config {
            panes: vec![
                Pane {
                    collapsed: Some(5.0),
                    ..pane("Inbox", 40.0, 20.0, 100.0)
                },
                pane("Message", 60.0, 10.0, 100.0),
            ],
            vertical: true,
            rtl,
            disabled: false,
        })
        .unwrap();
    }
}

#[test]
fn a_collapsible_last_pane_passes() {
    check(Config {
        panes: vec![
            pane("Code", 60.0, 20.0, 100.0),
            Pane {
                collapsed: Some(0.0),
                ..pane("Terminal", 40.0, 20.0, 100.0)
            },
        ],
        ..three()
    })
    .unwrap();
}

#[test]
fn a_collapsible_middle_pane_passes() {
    check(Config {
        panes: vec![
            pane("Files", 25.0, 10.0, 100.0),
            Pane {
                collapsed: Some(0.0),
                ..pane("Editor", 50.0, 20.0, 100.0)
            },
            pane("Preview", 25.0, 0.0, 40.0),
        ],
        ..three()
    })
    .unwrap();
}

#[test]
fn a_collapsed_middle_pane_the_pane_before_cannot_reopen_passes() {
    check(Config {
        panes: vec![
            pane("Files", 30.0, 20.0, 100.0),
            Pane {
                collapsed: Some(0.0),
                ..pane("Editor", 40.0, 30.0, 100.0)
            },
            pane("Preview", 30.0, 0.0, 100.0),
        ],
        ..three()
    })
    .unwrap();
}

#[test]
fn a_reset_after_a_collapse_and_restore_shifted_the_panels_before_it_passes() {
    check(Config {
        panes: vec![
            pane("Files", 20.0, 0.0, 100.0),
            Pane {
                collapsed: Some(0.0),
                ..pane("Editor", 30.0, 10.0, 100.0)
            },
            pane("Preview", 20.0, 10.0, 40.0),
            pane("Notes", 30.0, 0.0, 100.0),
        ],
        ..three()
    })
    .unwrap();
}

#[test]
fn disabled_panes_pass() {
    check(Config {
        disabled: true,
        ..three()
    })
    .unwrap();
}

#[test]
fn a_bare_separator_that_drags_fails_on_its_semantics() {
    let config = three();
    let mut rt = run(config.clone(), true);
    let err = check_pattern(&mut rt, pattern(&config)).unwrap_err();
    let PatternError::Assertion { step, .. } = err else {
        panic!("{err:?}");
    };
    assert_eq!(
        step,
        "start: split/handle/0's role, name, orientation, adjust actions and disabled"
    );
}
