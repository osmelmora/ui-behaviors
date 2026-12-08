use rune::{Cx, Direction, El, Env, Key, KeyEvent, Runtime, Tx, col, el};
use rune_ui_behaviors::testing::{
    AreaPattern, ExpectedAreaAxis, MissingSemantics, Pattern, PatternError, PatternReport,
    check_pattern,
};
use rune_ui_behaviors::{Area, AreaState, lens};
use ui_behaviors::area::Reason;
use ui_behaviors::number::Grid;
use ui_behaviors::{Area as Model, LayoutDirection, Point};

const FRAME: f64 = 1.0 / 60.0;

#[derive(Clone, Copy, PartialEq)]
enum Setup {
    Mix,
    Color,
    Unit,
    Dense,
}

struct App {
    setup: Setup,
    value: Point,
    area: AreaState,
    commits: Vec<String>,
    refuse: bool,
    app_keys: u64,
    end_at_max_reaches_the_app: bool,
}

fn stop(key: &'static str) -> El {
    el().key(key)
        .size(40.0, 20.0)
        .label(key)
        .focusable(true)
        .on_key(|_: &mut App, _: &KeyEvent, _: &mut Tx| false)
}

fn color_words(x: f64, y: f64) -> String {
    format!("{x}% saturation, {y}% brightness")
}

fn reason(reason: Reason) -> &'static str {
    match reason {
        Reason::TrackPress => "track-press",
        Reason::Drag => "drag",
        Reason::StepKey => "step-key",
        Reason::Imperative => "imperative",
    }
}

fn area(setup: Setup) -> Area<App> {
    let area = Area::new("pad", lens!(App => area), |s: &App| s.value)
        .on_change(|s: &mut App, change, _: &mut Tx| {
            if s.refuse {
                return false;
            }
            s.value = change.value;
            true
        })
        .on_commit(|s: &mut App, commit, _: &mut Tx| {
            assert!(s.commits.len() < 200, "the checker committed 200 times");
            let v = commit.value;
            let entry = format!("{}, {} ({})", v.x, v.y, reason(commit.reason));
            s.commits.push(entry);
        });
    match setup {
        Setup::Mix => area.axis_labels("Warmth", "Energy"),
        Setup::Color => area.value_text(|_, view| color_words(view.value.x, view.value.y)),
        Setup::Unit | Setup::Dense => area,
    }
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let (name, dir) = match s.setup {
        Setup::Color => ("Color", LayoutDirection::RightToLeft),
        Setup::Mix | Setup::Unit | Setup::Dense => ("Mix", LayoutDirection::LeftToRight),
    };
    let setup = s.setup;
    let surface = area(setup)
        .view(s, cx, name, dir, el().size(200.0, 100.0))
        .absolute(100.0, 60.0);
    let root = col()
        .size(640.0, 400.0)
        .child(stop("before"))
        .child(
            el().size(400.0, 220.0)
                .child(surface)
                .on_key_preview(|s: &mut App, key: &KeyEvent, _: &mut Tx| {
                    let at_max = s.value.x == s.area.model().x().max();
                    if s.end_at_max_reaches_the_app && key.key == Key::End && at_max {
                        s.app_keys += 1;
                    }
                    false
                })
                .on_key(|s: &mut App, _: &KeyEvent, _: &mut Tx| {
                    s.app_keys += 1;
                    false
                }),
        )
        .child(stop("after"))
        .child(
            el().key("value")
                .role("status")
                .label(format!("{}, {}", s.value.x, s.value.y)),
        )
        .child(
            el().key("commits")
                .role("status")
                .label(s.commits.join("; ")),
        )
        .child(
            el().key("app-keys")
                .role("status")
                .label(s.app_keys.to_string()),
        )
        .child(
            el().key("refuse")
                .size(40.0, 20.0)
                .label("Refuse changes")
                .on_press(|s: &mut App| s.refuse = !s.refuse),
        )
        .child(el().key("lock").size(40.0, 20.0).label("Lock").on_press_tx(
            move |s: &mut App, tx: &mut Tx| {
                let locked = s.area.model().disabled();
                area(setup).set_disabled(s, !locked, tx);
            },
        ));
    match dir {
        LayoutDirection::LeftToRight => root,
        LayoutDirection::RightToLeft => root.dir(Direction::Rtl),
    }
}

fn run(setup: Setup) -> Runtime<App> {
    let hundred = Grid::new(0.0, 100.0, 1.0).unwrap();
    let (model, value) = match setup {
        Setup::Mix => (Model::new(hundred.clone(), hundred), Point::new(30.0, 70.0)),
        Setup::Color => (Model::new(hundred.clone(), hundred), Point::new(60.0, 80.0)),
        Setup::Unit => (Model::default(), Point::new(0.25, 0.5)),
        Setup::Dense => {
            let x = Grid::new(0.0, 1.0, 0.01).unwrap();
            let y = Grid::new(0.0, 1.0, 0.00001).unwrap();
            (Model::new(x, y), Point::new(0.25, 0.5))
        }
    };
    let app = App {
        setup,
        value,
        area: AreaState::new(model),
        commits: Vec::new(),
        refuse: false,
        app_keys: 0,
        end_at_max_reaches_the_app: false,
    };
    let mut rt = Runtime::new(app, view, (640.0, 400.0), Env::default());
    rt.frame(FRAME);
    rt
}

fn axis(min: f64, max: f64, step: f64, label: Option<&str>) -> ExpectedAreaAxis {
    ExpectedAreaAxis {
        min,
        max,
        step,
        label: label.map(str::to_owned),
    }
}

fn pattern(setup: Setup) -> AreaPattern {
    let (name, x, y, initial) = match setup {
        Setup::Mix => (
            "Mix",
            axis(0.0, 100.0, 1.0, Some("Warmth")),
            axis(0.0, 100.0, 1.0, Some("Energy")),
            (30.0, 70.0),
        ),
        Setup::Color => (
            "Color",
            axis(0.0, 100.0, 1.0, None),
            axis(0.0, 100.0, 1.0, None),
            (60.0, 80.0),
        ),
        Setup::Unit => (
            "Mix",
            axis(0.0, 1.0, 0.01, None),
            axis(0.0, 1.0, 0.01, None),
            (0.25, 0.5),
        ),
        Setup::Dense => (
            "Mix",
            axis(0.0, 1.0, 0.01, None),
            axis(0.0, 1.0, 0.00001, None),
            (0.25, 0.5),
        ),
    };
    AreaPattern {
        surface_key: "pad".into(),
        thumb_key: "pad/thumb".into(),
        name: name.into(),
        before_key: "before".into(),
        after_key: "after".into(),
        x,
        y,
        initial,
        value_text: (setup == Setup::Color).then_some(color_words as fn(f64, f64) -> String),
        rtl: setup == Setup::Color,
        value_key: "value".into(),
        commits_key: "commits".into(),
        app_keys_key: "app-keys".into(),
        refuse_key: "refuse".into(),
        disable_key: "lock".into(),
    }
}

fn passes_but_for_the_role_description(result: Result<PatternReport, PatternError>) {
    let report = match result {
        Err(PatternError::UnsupportedSemantics(report)) => report,
        other => panic!("expected every check to pass: {other:?}"),
    };
    let missing: Vec<(Option<&str>, MissingSemantics, &str)> = (report.unsupported.iter())
        .map(|u| (u.node_key.as_deref(), u.semantics, u.expected.as_str()))
        .collect();
    assert_eq!(
        missing,
        [(
            Some("pad/thumb"),
            MissingSemantics::RoleDescription,
            "2D slider"
        )]
    );
    assert!(report.assertions > 1000, "{} assertions", report.assertions);
}

#[test]
fn an_xy_pad_passes_but_for_the_role_description() {
    let mut rt = run(Setup::Mix);
    let result = check_pattern(&mut rt, Pattern::Area(Box::new(pattern(Setup::Mix))));
    passes_but_for_the_role_description(result);
}

#[test]
fn a_right_to_left_color_square_with_its_own_value_text_passes_but_for_the_role_description() {
    let mut rt = run(Setup::Color);
    let result = check_pattern(&mut rt, Pattern::Area(Box::new(pattern(Setup::Color))));
    passes_but_for_the_role_description(result);
}

#[test]
fn an_area_on_vercels_default_axes_passes_but_for_the_role_description() {
    let mut rt = run(Setup::Unit);
    let result = check_pattern(&mut rt, Pattern::Area(Box::new(pattern(Setup::Unit))));
    passes_but_for_the_role_description(result);
}

#[test]
fn an_area_with_a_hundred_thousand_steps_passes_in_as_few_keys_as_one_with_a_hundred() {
    let mut rt = run(Setup::Dense);
    let result = check_pattern(&mut rt, Pattern::Area(Box::new(pattern(Setup::Dense))));
    passes_but_for_the_role_description(result);
}

#[test]
fn an_area_whose_end_at_x_max_reaches_the_app_fails() {
    let mut rt = run(Setup::Mix);
    rt.state.end_at_max_reaches_the_app = true;
    let result = check_pattern(&mut rt, Pattern::Area(Box::new(pattern(Setup::Mix))));
    match result {
        Err(PatternError::Assertion { step, .. }) => assert_eq!(
            step,
            "End at x's max on the thumb: the keys that reached the app"
        ),
        other => panic!("expected the keys that reached the app to fail: {other:?}"),
    }
}
