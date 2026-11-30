use rune::{Cx, El, Env, KeyEvent, Runtime, Tx, col, el, row, text};
use rune_ui_behaviors::testing::{
    AppCheck, ExpectedEdge, ExpectedOption, ExpectedOrientation, Pattern, PatternError,
    RadioGroupPattern, check_pattern,
};
use rune_ui_behaviors::{RadioGroup, lens};
use ui_behaviors::{Edge, Item, LayoutDirection, Orientation};

const PLANS: [(&str, bool); 4] = [
    ("Alpha", true),
    ("Beta", false),
    ("Gamma", true),
    ("Delta", true),
];

struct Plan {
    name: String,
    enabled: bool,
}

impl Item for Plan {
    type Key = String;
    fn key(&self) -> String {
        self.name.clone()
    }
    fn label(&self) -> &str {
        &self.name
    }
    fn disabled(&self) -> bool {
        !self.enabled
    }
}

#[derive(Clone, Copy)]
struct Config {
    dir: LayoutDirection,
    edge: Edge,
    required: bool,
    segmented: Option<Orientation>,
    checked: Option<&'static str>,
    rune_core_group: bool,
    focusable_scroller: bool,
    web_focus: bool,
}

const DEFAULT: Config = Config {
    dir: LayoutDirection::LeftToRight,
    edge: Edge::Wrap,
    required: false,
    segmented: None,
    checked: None,
    rune_core_group: false,
    focusable_scroller: false,
    web_focus: false,
};

struct App {
    plans: Vec<Plan>,
    state: ui_behaviors::RadioGroup<String>,
    config: Config,
    changes: usize,
    app_keys: usize,
    default_presses: usize,
}

fn radios(config: Config) -> RadioGroup<App, Vec<Plan>> {
    let radios = RadioGroup::new("plans", lens!(App => plans, state))
        .radio(|_, radio| text(radio.label.to_string()).size(60.0, 24.0))
        .required(config.required)
        .on_change(|s: &mut App, _, _: &mut Tx| s.changes += 1);
    match config.segmented {
        Some(orientation) => radios.orientation(orientation),
        None => radios,
    }
}

fn stop(key: &'static str) -> El {
    el().key(key)
        .label(key)
        .role("button")
        .focusable(true)
        .size(60.0, 24.0)
        .on_key(|_: &mut App, _: &KeyEvent, _: &mut Tx| false)
}

fn count(key: &'static str, n: usize) -> El {
    el().key(key)
        .role("status")
        .label(n.to_string())
        .size(40.0, 24.0)
}

/// Rune core's own radio group: a focus group whose items press when it moves onto them.
fn core_group(s: &App) -> El {
    let n = s.plans.len();
    let checked = s.state.checked();
    let stop = s.state.tab_stop(&s.plans);
    let radios = s.plans.iter().enumerate().map(|(i, plan)| {
        let radio = el()
            .key(format!("plans/row/{}", plan.name))
            .role("radio")
            .label(plan.name.clone())
            .size(60.0, 24.0)
            .checked(checked == Some(&plan.name))
            .position_in_set(i + 1, n);
        if !plan.enabled {
            return radio.disabled(true);
        }
        let name = plan.name.clone();
        radio
            .focusable(true)
            .focus_selected(stop == Some(i))
            .on_press(move |s: &mut App| {
                let App { plans, state, .. } = s;
                if state.check(plans, &name) {
                    s.changes += 1;
                }
            })
    });
    col()
        .key("plans")
        .role("radiogroup")
        .label("Plan")
        .focus_group()
        .children(radios)
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    if s.config.web_focus {
        cx.web_focus();
    }
    let group = match (s.config.rune_core_group, s.config.segmented) {
        (true, _) => core_group(s),
        (false, Some(Orientation::Horizontal)) => {
            radios(s.config).view(s, cx, row().gap(2.0), "Plan", s.config.dir)
        }
        (false, _) => {
            radios(s.config).view(s, cx, group_container(s).gap(2.0), "Plan", s.config.dir)
        }
    };
    let pick = el()
        .key("pick")
        .role("button")
        .label("Pick Delta")
        .size(60.0, 24.0)
        .on_press(|s: &mut App| {
            let App { plans, state, .. } = s;
            state.check(plans, &"Delta".to_owned());
        });
    let default = el()
        .key("default")
        .role("button")
        .label(s.default_presses.to_string())
        .size(40.0, 24.0)
        .default_button()
        .on_press(|s: &mut App| s.default_presses += 1);
    col()
        .child(stop("before"))
        .child(group)
        .child(stop("after"))
        .child(
            row()
                .child(pick)
                .child(default)
                .child(count("changes", s.changes))
                .child(count("app-keys", s.app_keys)),
        )
        .on_key(|s: &mut App, _: &KeyEvent, _: &mut Tx| {
            s.app_keys += 1;
            false
        })
}

fn runtime(config: Config, full_keyboard_access: bool) -> Runtime<App> {
    let mut plans: Vec<Plan> = PLANS
        .map(|(name, _)| Plan {
            name: name.to_owned(),
            enabled: true,
        })
        .into();
    let mut state = ui_behaviors::RadioGroup::new().with_edge(config.edge);
    if let Some(name) = config.checked {
        assert!(state.check(&plans, &name.to_owned()), "{name} is listed");
    }
    for (plan, (_, enabled)) in plans.iter_mut().zip(PLANS) {
        plan.enabled = enabled;
    }
    let app = App {
        plans,
        state,
        config,
        changes: 0,
        app_keys: 0,
        default_presses: 0,
    };
    let mut rt = Runtime::new(app, view, (480.0, 320.0), Env::default());
    rt.set_full_keyboard_access(full_keyboard_access);
    rt.frame(0.0);
    rt
}

fn pattern(config: Config) -> RadioGroupPattern {
    RadioGroupPattern {
        group_key: "plans".into(),
        name: "Plan".into(),
        before_key: "before".into(),
        after_key: "after".into(),
        radios: PLANS
            .map(|(name, enabled)| ExpectedOption {
                name: name.into(),
                enabled,
                group: None,
            })
            .into(),
        checked: config.checked.map(str::to_owned),
        rtl: config.dir == LayoutDirection::RightToLeft,
        edge: match config.edge {
            Edge::Wrap => ExpectedEdge::Wrap,
            Edge::Clamp => ExpectedEdge::Clamp,
        },
        required: config.required,
        orientation: config.segmented.map(|o| match o {
            Orientation::Horizontal => ExpectedOrientation::Horizontal,
            Orientation::Vertical => ExpectedOrientation::Vertical,
        }),
        app_check: Some(AppCheck {
            button_key: "pick".into(),
            checks: "Delta".into(),
        }),
        changes_key: "changes".into(),
        app_keys_key: "app-keys".into(),
        default_button_key: "default".into(),
        web_focus: config.web_focus,
    }
}

fn check(config: Config, full_keyboard_access: bool) -> Result<usize, PatternError> {
    let mut rt = runtime(config, full_keyboard_access);
    check_pattern(&mut rt, Pattern::RadioGroup(Box::new(pattern(config))))
        .map(|report| report.assertions)
}

fn passes(config: Config) {
    for web_focus in [false, true] {
        for full_keyboard_access in [true, false] {
            match check(
                Config {
                    web_focus,
                    ..config
                },
                full_keyboard_access,
            ) {
                Ok(assertions) => assert!(assertions > 1000, "{assertions} assertions"),
                Err(error) => panic!(
                    "web focus {web_focus}, full keyboard access {full_keyboard_access}: {error:?}"
                ),
            }
        }
    }
}

#[test]
fn left_to_right_wrapping_with_nothing_checked() {
    passes(DEFAULT);
}

#[test]
fn a_checked_radio_the_app_disabled_gives_the_stop_to_the_first_enabled_one() {
    passes(Config {
        checked: Some("Beta"),
        ..DEFAULT
    });
}

#[test]
fn required_right_to_left_clamped_with_a_radio_checked() {
    passes(Config {
        dir: LayoutDirection::RightToLeft,
        edge: Edge::Clamp,
        required: true,
        checked: Some("Gamma"),
        ..DEFAULT
    });
}

#[test]
fn a_horizontal_segmented_control_right_to_left() {
    passes(Config {
        dir: LayoutDirection::RightToLeft,
        segmented: Some(Orientation::Horizontal),
        checked: Some("Alpha"),
        ..DEFAULT
    });
}

#[test]
fn a_vertical_segmented_control_clamped() {
    passes(Config {
        edge: Edge::Clamp,
        segmented: Some(Orientation::Vertical),
        ..DEFAULT
    });
}

#[test]
fn rune_cores_own_radio_group_fails_the_pattern() {
    let config = Config {
        rune_core_group: true,
        ..DEFAULT
    };
    assert_eq!(
        check(config, true),
        Err(PatternError::Assertion {
            step: "arrows: Down from Alpha: keys that reached the app".into(),
            expected: "0".into(),
            observed: "1".into(),
        }),
        "core's group moves on an arrow it leaves unconsumed, so the app sees it too"
    );
}

fn group_container(s: &App) -> El {
    if s.config.focusable_scroller {
        col()
            .focusable(true)
            .tab_index(-1)
            .scroll(rune::ScrollSpec::default())
    } else {
        col()
    }
}

fn passes_on(rt: &mut Runtime<App>, config: Config) {
    let report = check_pattern(rt, Pattern::RadioGroup(Box::new(pattern(config))))
        .map(|report| report.assertions);
    assert!(report.is_ok(), "{report:?}");
}

#[test]
fn a_radio_focused_before_the_check_passes() {
    let mut rt = runtime(DEFAULT, true);
    rt.update(|_, tx| tx.focus("plans/row/Alpha", true));
    rt.frame(1.0 / 60.0);
    assert!(
        rt.elements()
            .iter()
            .any(|e| e.focused && e.key.as_deref() == Some("plans/row/Alpha"))
    );
    passes_on(&mut rt, DEFAULT);
}

#[test]
fn a_group_inside_a_focusable_scroller_passes() {
    let config = Config {
        focusable_scroller: true,
        ..DEFAULT
    };
    let mut rt = runtime(config, true);
    passes_on(&mut rt, config);
}
