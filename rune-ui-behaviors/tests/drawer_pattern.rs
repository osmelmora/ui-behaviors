use rune::{Cx, El, Env, Runtime, Transition, Tx, col, el, text};
use rune_ui_behaviors::testing::{
    DialogPattern, DrawerEdge, DrawerPattern, OverlayFixture, Pattern, PatternError, PatternReport,
    check_pattern,
};
use rune_ui_behaviors::{Drawer, DrawerState, Layer, Window, lens, window};
use ui_behaviors::Overlays;
use ui_behaviors::drawer::{self, Side, SnapPoint, SnapReason};
use ui_behaviors::popup::{CloseReason, Input};

const WINDOW: Window<App> = window!(App => overlays);
const SIZE: (f32, f32) = (480.0, 800.0);
const DEPTH: f32 = 600.0;
const SIDE_DEPTH: f32 = DEPTH * 0.5;

#[derive(Clone, Copy, PartialEq)]
enum Break {
    Nothing,
    SnapsTwice,
    HandleMisnamed,
}

struct App {
    overlays: Overlays,
    sheet: DrawerState,
    side: Side,
    rtl: bool,
    locked: bool,
    outside: usize,
    snaps: usize,
    refusals: usize,
    breaks: Break,
}

fn wiring() -> Drawer<App> {
    Drawer::new("goal", WINDOW, lens!(App => sheet))
        .transition(Transition::none())
        .surface(|s: &App| match s.side {
            Side::Bottom | Side::Top => col().h(DEPTH),
            _ => col().w(SIDE_DEPTH).items_end(),
        })
        .dismissible(|s: &App| !s.locked)
        .on_dismiss_refused(|s: &mut App, _: CloseReason, _: &mut Tx| s.refusals += 1)
        .on_snap_change(|s: &mut App, _: SnapPoint, _: SnapReason, _: &mut Tx| {
            s.snaps += match s.breaks {
                Break::SnapsTwice => 2,
                _ => 1,
            }
        })
}

fn button(key: &str, name: &str) -> El {
    el().key(key)
        .role("button")
        .label(name)
        .focusable(true)
        .size(120.0, 24.0)
}

fn counter(key: &str, count: usize) -> El {
    el().key(key)
        .role("status")
        .label(count.to_string())
        .size(40.0, 20.0)
}

fn content(s: &App, inner: &mut Layer<App>) -> El {
    let handle = wiring().handle(s, inner, "Resize", el().size(60.0, 12.0));
    let handle = match s.breaks {
        Break::HandleMisnamed => handle.label("Grip"),
        _ => handle,
    };
    let column = match s.side {
        Side::Bottom | Side::Top => col(),
        _ => col().items_end(),
    };
    column
        .child(handle)
        .child(inner.title(text("Move goal")))
        .child(inner.description(text("Set your daily activity goal.")))
        .child(button("submit", "Submit"))
        .child(button("lock", "Lock").on_press(|s: &mut App| s.locked = !s.locked))
        .child(
            button("cancel", "Cancel").on_press_tx(|s: &mut App, tx: &mut Tx| {
                wiring().dispatch(s, Input::Close(CloseReason::Programmatic), tx)
            }),
        )
        .child(counter("snaps", s.snaps))
        .child(counter("refusals", s.refusals))
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let mut layer = Layer::new(WINDOW, s).rtl(s.rtl);
    let trigger = wiring().view(s, cx, "Move goal", &mut layer, |s, _, inner| {
        content(s, inner)
    });
    let page = col()
        .pl(match s.side {
            Side::Left | Side::Start => SIDE_DEPTH,
            _ => 0.0,
        })
        .gap(10.0)
        .child(button("outside", &s.outside.to_string()).on_press(|s: &mut App| s.outside += 1))
        .child(button("before", "Before"))
        .child(trigger)
        .child(button("after", "After"));
    layer
        .mount(page)
        .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
}

fn runtime(side: Side, breaks: Break) -> Runtime<App> {
    runtime_in(side, false, breaks)
}

fn runtime_in(side: Side, rtl: bool, breaks: Break) -> Runtime<App> {
    let points = vec![
        SnapPoint::Fraction(0.25),
        SnapPoint::Fraction(0.5),
        SnapPoint::Content,
    ];
    let app = App {
        overlays: Overlays::new(),
        sheet: DrawerState::new(drawer::Drawer::new(side, points)),
        side,
        rtl,
        locked: false,
        outside: 0,
        snaps: 0,
        refusals: 0,
        breaks,
    };
    let mut rt = Runtime::new(app, view, SIZE, Env::default());
    rt.poll = Some(|s: &mut App, now, tx| WINDOW.poll(s, now, tx));
    rt.set_full_keyboard_access(true);
    rt.frame(0.0);
    rt
}

fn pattern(edge: DrawerEdge, room: f32, depth: f32) -> DrawerPattern {
    DrawerPattern {
        dialog: DialogPattern {
            fixture: OverlayFixture {
                trigger_key: "goal".into(),
                before_key: "before".into(),
                after_key: "after".into(),
                name: "Move goal".into(),
                outside_key: "outside".into(),
            },
            title: "Move goal".into(),
            description: Some("Set your daily activity goal.".into()),
            initial_focus: "goal/handle".into(),
            stops: ["goal/handle", "submit", "lock", "cancel"]
                .map(String::from)
                .into(),
            close_key: "cancel".into(),
            refuse_toggle: Some("lock".into()),
        },
        edge,
        room,
        extents: vec![room * 0.25, room * 0.5, depth],
        grip_key: "goal/title".into(),
        handle_key: "goal/handle".into(),
        handle_name: "Resize".into(),
        snaps_key: "snaps".into(),
        refusals_key: "refusals".into(),
    }
}

fn bottom() -> DrawerPattern {
    pattern(DrawerEdge::Bottom, SIZE.1, DEPTH)
}

fn passes(result: Result<PatternReport, PatternError>) -> PatternReport {
    match result {
        Ok(report) => report,
        other => panic!("expected a full pass: {other:?}"),
    }
}

fn fails_at(result: Result<PatternReport, PatternError>, at: &str) {
    assert!(
        matches!(&result, Err(PatternError::Assertion { step, .. }) if step == at),
        "{result:?}"
    );
}

#[test]
fn a_bottom_drawer_passes_the_drawer_pattern() {
    let mut rt = runtime(Side::Bottom, Break::Nothing);
    let report = passes(check_pattern(&mut rt, Pattern::Drawer(Box::new(bottom()))));
    assert!(report.assertions > 200, "{} assertions", report.assertions);
}

#[test]
fn a_left_drawer_passes_the_drawer_pattern() {
    let mut rt = runtime(Side::Left, Break::Nothing);
    let pattern = pattern(DrawerEdge::Left, SIZE.0, SIDE_DEPTH);
    passes(check_pattern(&mut rt, Pattern::Drawer(Box::new(pattern))));
}

#[test]
fn a_start_drawer_right_to_left_passes_the_drawer_pattern_against_the_right_edge() {
    let mut rt = runtime_in(Side::Start, true, Break::Nothing);
    let pattern = pattern(DrawerEdge::Right, SIZE.0, SIDE_DEPTH);
    passes(check_pattern(&mut rt, Pattern::Drawer(Box::new(pattern))));
}

#[test]
fn the_drawer_check_counts_what_the_app_hears_after_every_step() {
    let mut rt = runtime(Side::Bottom, Break::SnapsTwice);
    let result = check_pattern(&mut rt, Pattern::Drawer(Box::new(bottom())));
    fails_at(
        result,
        "the handle's outward arrow: snap point changes the app heard",
    );
}

#[test]
fn the_drawer_check_reads_the_handle_after_every_step() {
    let mut rt = runtime(Side::Bottom, Break::HandleMisnamed);
    let result = check_pattern(&mut rt, Pattern::Drawer(Box::new(bottom())));
    fails_at(
        result,
        "Enter opens it at its first snap point: the handle is a button named and controlling \
         the drawer",
    );
}
