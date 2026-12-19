use std::time::Duration;

use rune::{Cx, El, Env, LiveRegion, Runtime, Tx, col, el, row, text};
use rune_ui_behaviors::testing::{
    ExpectedToast, ExpectedToastButton, Pattern, PatternError, ToasterPattern, check_pattern,
};
use rune_ui_behaviors::{Layer, Toaster, ToasterState, Window, lens, window};
use ui_behaviors::Overlays;
use ui_behaviors::toast::{Action, Config, Kind, Lifetime, Options, Reason};

const FRAME: f64 = 1.0 / 60.0;

struct App {
    overlays: Overlays,
    toasts: ToasterState<u32>,
    actions: usize,
    dismissals: Vec<Reason>,
    flaw: Option<Flaw>,
    layout: Layout,
    grown: bool,
}

/// How the kit lays out a toast with an action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Layout {
    ButtonsBelow,
    ActionAtTheLeftEdge,
    ButtonsCoverIt,
}

/// A mistake of the app or its kit that the check must catch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Flaw {
    ButtonsSkippedByTab,
    LiveBookkeeping,
    /// A press on a toast grows the region over the window, so the pointer never leaves it.
    PressGrowsTheRegion,
}

const WINDOW: Window<App> = window!(App => overlays);

fn options(key: u32) -> Options {
    let secs = |s: f64| Lifetime::For(Duration::from_secs_f64(s));
    match key {
        0 => Options::new("Event created")
            .description("Friday at 10:00 AM")
            .lifetime(secs(4.0))
            .action(Action::new("Undo"))
            .cancel("Dismiss"),
        1 => Options::new("Copied").lifetime(secs(3.5)),
        2 => Options::new("Couldn't upload photo.")
            .description("Check your connection.")
            .kind(Kind::Error)
            .action(Action {
                label: "Retry".into(),
                dismisses: false,
            })
            .cancel("Dismiss"),
        _ => Options {
            dismissible: Some(false),
            ..Options::new("Uploading report.pdf")
                .kind(Kind::Loading)
                .cancel("Cancel")
        },
    }
}

fn toaster() -> Toaster<App, u32> {
    Toaster::new("toasts", WINDOW, lens!(App => toasts))
        .region(|s: &App, _| match s.grown {
            true => col().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)),
            false => col()
                .pin(None, None, Some(10.0), Some(10.0))
                .w(260.0)
                .gap(8.0),
        })
        .toast(|s: &App, _, parts| {
            if s.layout != Layout::ButtonsBelow && parts.action.is_some() {
                let toast = row().w(240.0).h(64.0).children(parts.action);
                return match s.layout {
                    Layout::ButtonsCoverIt => toast.children(parts.close),
                    _ => toast.child(parts.title).children(parts.close),
                };
            }
            let toast = col()
                .w(240.0)
                .padding(6.0)
                .gap(4.0)
                .child(parts.title)
                .children(parts.description)
                .child(row().gap(6.0).children(parts.action).children(parts.close));
            match s.flaw {
                Some(Flaw::PressGrowsTheRegion) => toast.on_press(|s: &mut App| s.grown = true),
                _ => toast,
            }
        })
        .button(|s: &App, _, label| {
            let button = text(label.to_owned()).px(6.0).h(22.0);
            let button = match s.layout {
                Layout::ButtonsBelow => button,
                Layout::ActionAtTheLeftEdge => button.h(64.0),
                Layout::ButtonsCoverIt => button.w(120.0).h(64.0),
            };
            match s.flaw {
                Some(Flaw::ButtonsSkippedByTab) => button.tab_index(-1),
                _ => button,
            }
        })
        .on_action(|s: &mut App, _: &u32, _: &mut Tx| s.actions += 1)
        .on_dismiss(|s: &mut App, _, reason, _: &mut Tx| s.dismissals.push(reason))
}

fn reasons(dismissals: &[Reason]) -> String {
    let names: Vec<String> = dismissals.iter().map(|r| format!("{r:?}")).collect();
    names.join(" ")
}

fn log(s: &App, key: &'static str, name: String) -> El {
    let log = el().key(key).role("status").label(name).size(200.0, 24.0);
    match s.flaw {
        Some(Flaw::LiveBookkeeping) => log,
        _ => log.live_region(LiveRegion::Off),
    }
}

fn trigger(key: u32) -> El {
    el().key(format!("show-{key}"))
        .role("button")
        .label(format!("Show {key}"))
        .focusable(true)
        .size(100.0, 24.0)
        .on_press(move |s: &mut App, tx: &mut Tx| toaster().add(s, key, options(key), tx))
}

fn view(s: &App, _: &mut Cx<App>) -> El {
    let mut layer = Layer::new(WINDOW, s);
    let page = col()
        .gap(8.0)
        .padding(10.0)
        .child(el().key("away").size(200.0, 40.0))
        .children((0..4).map(trigger).collect::<Vec<_>>())
        .child(log(s, "actions", s.actions.to_string()))
        .child(log(s, "dismissals", reasons(&s.dismissals)));
    toaster().view(s, &mut layer);
    layer.mount(page).expect("the layer mounts")
}

fn poll(s: &mut App, now: f64, tx: &mut Tx) -> bool {
    WINDOW.poll_with(s, now, tx, &[&|s, now, tx| toaster().poll(s, now, tx)])
}

fn button(key: u32, part: &str, name: &str, closes: bool) -> ExpectedToastButton {
    ExpectedToastButton {
        key: format!("toasts/toast/{key}/{part}"),
        name: name.into(),
        closes,
    }
}

fn pattern(max_visible: usize) -> ToasterPattern {
    let toast = |key: u32| ExpectedToast {
        trigger_key: format!("show-{key}"),
        key: format!("toasts/toast/{key}"),
        title: String::new(),
        description: None,
        assertive: false,
        lifetime: Some(5.0),
        dismissible: true,
        action: None,
        close: None,
    };
    ToasterPattern {
        region_key: "toasts".into(),
        region_name: "Notifications".into(),
        max_visible,
        toasts: vec![
            ExpectedToast {
                title: "Event created".into(),
                description: Some("Friday at 10:00 AM".into()),
                lifetime: Some(4.0),
                action: Some(button(0, "action", "Undo", true)),
                close: Some(button(0, "close", "Dismiss", true)),
                ..toast(0)
            },
            ExpectedToast {
                title: "Copied".into(),
                lifetime: Some(3.5),
                ..toast(1)
            },
            ExpectedToast {
                title: "Couldn't upload photo.".into(),
                description: Some("Check your connection.".into()),
                assertive: true,
                action: Some(button(2, "action", "Retry", false)),
                close: Some(button(2, "close", "Dismiss", true)),
                ..toast(2)
            },
            ExpectedToast {
                title: "Uploading report.pdf".into(),
                lifetime: None,
                dismissible: false,
                close: Some(button(3, "close", "Cancel", true)),
                ..toast(3)
            },
        ],
        away_key: "away".into(),
        actions_key: "actions".into(),
        dismissals_key: "dismissals".into(),
    }
}

fn app(config: Config) -> Runtime<App> {
    app_with(config, None, Layout::ButtonsBelow)
}

fn app_with(config: Config, flaw: Option<Flaw>, layout: Layout) -> Runtime<App> {
    let app = App {
        overlays: Overlays::new(),
        toasts: ToasterState::new(config),
        actions: 0,
        dismissals: Vec::new(),
        flaw,
        layout,
        grown: false,
    };
    let mut rt = Runtime::new(app, view, (720.0, 480.0), Env::default());
    rt.poll = Some(poll);
    rt.frame(0.0);
    rt.frame(FRAME);
    rt
}

#[test]
fn the_toaster_meets_its_pattern() {
    let mut rt = app(Config::default());
    let report = check_pattern(&mut rt, Pattern::Toaster(Box::new(pattern(3))));
    let report = report.unwrap_or_else(|error| panic!("{error:#?}"));
    assert!(report.assertions > 1000, "{}", report.assertions);
}

#[test]
fn a_toaster_that_shows_one_toast_at_a_time_meets_its_pattern() {
    let config = Config {
        max_visible: 1,
        ..Config::default()
    };
    let mut rt = app(config);
    let report = check_pattern(&mut rt, Pattern::Toaster(Box::new(pattern(1))));
    let report = report.unwrap_or_else(|error| panic!("{error:#?}"));
    assert!(report.assertions > 1000, "{}", report.assertions);
}

#[test]
fn a_toast_with_a_button_at_its_left_edge_or_all_over_it_meets_its_pattern() {
    for layout in [Layout::ActionAtTheLeftEdge, Layout::ButtonsCoverIt] {
        let mut rt = app_with(Config::default(), None, layout);
        check_pattern(&mut rt, Pattern::Toaster(Box::new(pattern(3))))
            .unwrap_or_else(|error| panic!("{layout:?}: {error:#?}"));
    }
}

#[test]
fn the_pattern_fails_a_flawed_toaster_or_fixture() {
    let flaws = [
        (Flaw::ButtonsSkippedByTab, "the buttons Tab reached"),
        (Flaw::LiveBookkeeping, "is not a live region"),
        (
            Flaw::PressGrowsTheRegion,
            "the pointer after a press let go, time up",
        ),
    ];
    for (flaw, failed) in flaws {
        let mut rt = app_with(Config::default(), Some(flaw), Layout::ButtonsBelow);
        let pattern = Pattern::Toaster(Box::new(pattern(3)));
        let err = check_pattern(&mut rt, pattern).unwrap_err();
        assert!(
            matches!(&err, PatternError::Assertion { step, .. } if step.contains(failed)),
            "{flaw:?}: {err:?}"
        );
    }
}
