use rune::{Cx, El, Transition, Tx, col, el, row, text};
use rune_ui_behaviors::testing::{
    DialogPattern, DrawerEdge, DrawerPattern, OverlayFixture, Pattern,
};
use rune_ui_behaviors::{Drawer, DrawerState, Layer, Window, lens, window};
use ui_behaviors::Overlays;
use ui_behaviors::drawer::{self, Side, SnapPoint, SnapReason};
use ui_behaviors::popup::{CloseReason, Input};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

pub struct DrawerStory {
    overlays: Overlays,
    sheet: DrawerState,
    locked: bool,
    outside: usize,
    snaps: usize,
    refusals: usize,
    slot: Slot,
}

staged!(DrawerStory);

const WINDOW: Window<DrawerStory> = window!(DrawerStory => overlays);
const SIZE: (f32, f32) = (720.0, 560.0);
const DEPTH: f32 = 420.0;
const POINTS: [SnapPoint; 3] = [
    SnapPoint::Fraction(0.25),
    SnapPoint::Fraction(0.5),
    SnapPoint::Content,
];

fn wiring() -> Drawer<DrawerStory> {
    Drawer::new("goal", WINDOW, lens!(DrawerStory => sheet))
        .transition(Transition::none())
        .dismissible(|s: &DrawerStory| !s.locked)
        .on_dismiss_refused(|s: &mut DrawerStory, _: CloseReason, _: &mut Tx| s.refusals += 1)
        .on_snap_change(|s: &mut DrawerStory, _: SnapPoint, _: SnapReason, _: &mut Tx| s.snaps += 1)
}

fn sheet(p: Pal) -> Drawer<DrawerStory> {
    wiring()
        .trigger(move |_, t| look::trigger(p, t.name, t.open, 160.0))
        .surface(move |_| look::surface(p).h(DEPTH).padding(20.0).gap(12.0))
}

fn close(s: &mut DrawerStory, tx: &mut Tx) {
    wiring().dispatch(s, Input::Close(CloseReason::Programmatic), tx);
}

fn action(p: Pal, key: &str, words: &str) -> El {
    look::button(p, words)
        .key(key.to_owned())
        .role("button")
        .label(words.to_owned())
        .focusable(true)
}

fn content(p: Pal, s: &DrawerStory, inner: &mut Layer<DrawerStory>) -> El {
    let grabber = el().w(48.0).h(6.0).radius(3.0).fill(p.line);
    let handle = row()
        .w_full()
        .h(18.0)
        .center()
        .radius(4.0)
        .focus_ring(2.0, 1.0, p.accent)
        .child(grabber);
    let handle = sheet(p).handle(s, inner, "Resize", handle);
    let lock = if s.locked {
        "Allow dismissal"
    } else {
        "Refuse dismissal"
    };
    let lock = action(p, "lock", lock)
        .w(150.0)
        .on_press(|s: &mut DrawerStory| s.locked = !s.locked);
    col()
        .gap(12.0)
        .child(handle)
        .child(inner.title(text("Move goal").font(look::TITLE).color(p.text)))
        .child(inner.description(look::caption(p, "Set your daily activity goal.")))
        .child(
            row()
                .gap(8.0)
                .child(action(p, "submit", "Submit"))
                .child(lock)
                .child(action(p, "cancel", "Cancel").on_press_tx(close)),
        )
        .child(
            look::readouts()
                .child(look::readout(p, "snaps", "Snap point changes", s.snaps))
                .child(look::readout(
                    p,
                    "refusals",
                    "Refused dismissals",
                    s.refusals,
                )),
        )
}

fn view(s: &DrawerStory, cx: &mut Cx<DrawerStory>) -> El {
    let p = look::pal(cx);
    let mut layer = Layer::new(WINDOW, s);
    let trigger = sheet(p).view(s, cx, "Move goal", &mut layer, move |s, _, inner| {
        content(p, s, inner)
    });
    let page = look::page(p, "Drawer", "Return opens it at its first snap point. Drag it by its title: a slow release settles on the nearest snap point, and a release below its smallest one or a flick down dismisses it. The handle moves it with the arrows, Home and End.")
        .child(row().child(look::outside(p, s.outside, |s: &mut DrawerStory| s.outside += 1).focusable(true)))
        .child(row().child(look::stop::<DrawerStory>(p, "before", "Before")))
        .child(row().child(trigger))
        .child(row().child(look::stop::<DrawerStory>(p, "after", "After")));
    layer
        .mount(page)
        .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
}

fn poll(s: &mut DrawerStory, now: f64, tx: &mut Tx) -> bool {
    WINDOW.poll(s, now, tx)
}

fn pattern(_: &DrawerStory) -> Pattern {
    let room = SIZE.1;
    Pattern::Drawer(Box::new(DrawerPattern {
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
        edge: DrawerEdge::Bottom,
        room,
        extents: vec![room * 0.25, room * 0.5, DEPTH],
        grip_key: "goal/title".into(),
        handle_key: "goal/handle".into(),
        handle_name: "Resize".into(),
        snaps_key: "snaps".into(),
        refusals_key: "refusals".into(),
    }))
}

const SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to the button"),
    Step::key(
        Press::Enter,
        "Return opens it at a quarter of the window, focus on the handle",
    ),
    Step::key(
        Press::Up,
        "Up on the handle moves it out to half the window",
    ),
    Step::key(Press::End, "End moves it to its own height"),
    Step::key(Press::Home, "Home moves it back to a quarter"),
    Step::key(Press::Escape, "Escape closes it, focus goes back"),
];

pub static DEF: Def<DrawerStory> = Def {
    path: "Overlays/Drawer",
    init: || DrawerStory {
        overlays: Overlays::new(),
        sheet: DrawerState::new(drawer::Drawer::new(Side::Bottom, POINTS.into())),
        locked: false,
        outside: 0,
        snaps: 0,
        refusals: 0,
        slot: Slot::default(),
    },
    view,
    poll: Some(poll),
    size: SIZE,
    widget: "goal",
    variants: &[Variant {
        name: "Move goal",
        apply: |_| {},
        start: "before",
        script: SCRIPT,
        pattern: Some(pattern),
    }],
};
