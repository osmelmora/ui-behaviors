//! A popup's own timer, end to end: `Window::poll` rings it, and the view answers with an
//! element keyed by the ring count, in bounded time.

use behaviors::Overlays;
use behaviors::overlay::{PopupId, Within};
use behaviors::popup::{Input, Opener, PopupKind, PopupPolicy};
use behaviors_rune::{Window, window};
use rune::{Cx, El, Env, Runtime, Transition, Tx, col, el};

const FRAME: f64 = 1.0 / 60.0;
/// Rune's floor between two timer polls (`window::TIMER_FRAME`).
const TIMER_FRAME: f64 = 0.016_667;
const TIMER: PopupId = PopupId("timer");

struct App {
    overlays: Overlays,
    rang_at: Vec<f64>,
    answered_at: Vec<(u64, f64)>,
}

const WINDOW: Window<App> = window!(App => overlays);

fn view(s: &App, _: &mut Cx<App>) -> El {
    let rung = s.overlays.ticks(TIMER);
    let root = col().w_full().h_full();
    if rung == 0 {
        return root;
    }
    root.child(
        el().key(format!("timer/tick/{rung}"))
            .size(0.0, 0.0)
            .transition(Transition::none())
            .on_layout_tx(move |s: &mut App, _, tx| s.answered_at.push((rung, tx.clock()))),
    )
}

fn poll(s: &mut App, now: f64, tx: &mut Tx) -> bool {
    let before = s.overlays.ticks(TIMER);
    let changed = WINDOW.poll(s, now, tx);
    if s.overlays.ticks(TIMER) != before {
        s.rang_at.push(now);
    }
    changed
}

/// A window with one open popup whose own timer is due at `due`.
fn timer_due(due: f64) -> Runtime<App> {
    let mut overlays = Overlays::new();
    let mut popup = overlays.popup(TIMER, PopupPolicy::preset(PopupKind::Popover));
    let _ = popup.apply(Input::Open(Opener::Programmatic));
    let _ = overlays.commit(TIMER, Within::PAGE, popup, 0.0);
    overlays.tick_at(TIMER, Some(due), 0.0);
    let app = App {
        overlays,
        rang_at: Vec::new(),
        answered_at: Vec::new(),
    };
    let mut rt = Runtime::new(app, view, (400.0, 300.0), Env::default());
    rt.poll = Some(poll);
    rt.frame(0.0);
    rt
}

#[test]
fn a_timer_due_inside_one_long_frame_is_answered_a_timer_frame_after_it_rings() {
    let mut rt = timer_due(0.5);
    rt.frame(1.0);

    let [rang] = rt.state.rang_at[..] else {
        panic!("one ring: {:?}", rt.state.rang_at)
    };
    let [(1, answered)] = rt.state.answered_at[..] else {
        panic!("one answer: {:?}", rt.state.answered_at)
    };
    println!("due 0.5, rang at {rang}, answered at {answered}");
    assert!((0.5..=0.5 + TIMER_FRAME).contains(&rang), "{rang}");
    assert!(
        answered > rang && answered <= rang + TIMER_FRAME + 1e-9,
        "{answered}"
    );
}

#[test]
fn stepped_frame_by_frame_a_timer_rings_at_its_due_time_and_is_answered_the_frame_after() {
    let mut rt = timer_due(0.1);
    rt.frame(0.099);
    assert!(rt.state.rang_at.is_empty(), "not at 99 ms");
    rt.frame(0.001);
    assert_eq!(rt.state.rang_at, [0.1]);
    assert!(rt.state.answered_at.is_empty());
    rt.frame(FRAME);
    assert_eq!(rt.state.answered_at.len(), 1, "one frame later");

    for _ in 0..5 {
        rt.frame(FRAME);
    }
    assert_eq!(rt.state.rang_at.len(), 1);
    assert_eq!(rt.state.answered_at.len(), 1);
}
