use rune::rune_json::Value;
use rune::{Key, Runtime};
use ui_behaviors::drawer::Physics;

use super::overlay::{self, DialogPattern, PLAIN, PatternRun};
use super::{PatternError, PatternReport, all, bounds, middle, states};

const DIALOG: &str = "dialog";
const BUTTON: &str = "button";
const SLOW_SECONDS: f64 = 0.03;
const SLOW_SHARE_OF_FLING: f64 = 2.0 / 3.0;
const SLOW_STEP: f32 =
    (Physics::IOS.fling_points_per_ms * 1000.0 * SLOW_SECONDS * SLOW_SHARE_OF_FLING) as f32;
const FLING_MOVES: usize = 6;
const FLING_SECONDS: f64 = 0.008;
/// A flick toward the edge just past the fling speed, whose projection falls short of 0.
const NUDGE_POINTS: f32 = 12.0;
const NUDGE_MOVES: usize = 2;
const NUDGE_SECONDS: f64 = 0.01;
const SPRING_SECONDS: f64 = 1.0;

/// The window edge a drawer is against, with start and end resolved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawerEdge {
    /// The top edge.
    Top,
    /// The bottom edge.
    Bottom,
    /// The left edge.
    Left,
    /// The right edge.
    Right,
}

/// A modal drawer with a title, a handle, and two snap points or more.
#[derive(Clone, Debug)]
pub struct DrawerPattern {
    /// The dialog it is. The check runs [`Pattern::Dialog`](super::Pattern::Dialog) with it
    /// first, so the drawer opens on Enter at its first snap point there too. Its
    /// `refuse_toggle` is required: the refused swipe turns refusal on with it.
    pub dialog: DialogPattern,
    /// The edge it is against.
    pub edge: DrawerEdge,
    /// The window's size along the drawer's axis, in points.
    pub room: f32,
    /// How much of the drawer each snap point shows, in points, ascending: what the fixture's
    /// snap points resolve to in its window. It opens on the first. At least two, at least 30
    /// points apart, the first at least 40, and the handle and the dialog's stops shown at the
    /// first. Only from 140 points does a flick show whether it lands behind its direction.
    pub extents: Vec<f32>,
    /// An element of the drawer's content that takes no press of its own, where every drag of
    /// the check starts: its title.
    pub grip_key: String,
    /// The handle, a `button` in the drawer's content.
    pub handle_key: String,
    /// The handle's accessible name.
    pub handle_name: String,
    /// An element of the drawer's content whose accessible name is the number of snap point
    /// changes the app heard, whatever moved it.
    pub snaps_key: String,
    /// An element of the drawer's content whose accessible name is the number of dismissals
    /// the app refused, a swipe's included.
    pub refusals_key: String,
}

pub(super) fn check<S: 'static>(
    rt: &mut Runtime<S>,
    p: &DrawerPattern,
) -> Result<PatternReport, PatternError> {
    assert!(
        p.extents.len() >= 2,
        "the fixture gives two snap points or more"
    );
    assert!(
        p.dialog.refuse_toggle.is_some(),
        "the fixture gives a refusal toggle"
    );
    let dialog = overlay::check_dialog_waiting(rt, &p.dialog, false, SPRING_SECONDS)?;
    let mut run = PatternRun::new(rt);
    run.settle_waits_first = SPRING_SECONDS;
    let mut check = DrawerCheck {
        run,
        p,
        snaps: 0,
        refusals: 0,
    };
    check.run()?;
    let mut report = check.run.report;
    report.assertions += dialog.assertions;
    report.unsupported.extend(dialog.unsupported);
    report.result()
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Focus<'a> {
    On(&'a str),
    /// The drawer itself, where a press on content that takes no focus leaves it.
    Drawer,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Expected<'a> {
    Closed {
        ring: bool,
    },
    Open {
        at: usize,
        focus: Focus<'a>,
        ring: bool,
    },
}

struct DrawerCheck<'a, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'a DrawerPattern,
    snaps: u64,
    refusals: u64,
}

impl<S: 'static> DrawerCheck<'_, S> {
    fn run(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        let (first, last) = (0, p.extents.len() - 1);
        let initial = p.dialog.initial_focus.as_str();
        let handle = p.handle_key.as_str();
        let at = |at| Expected::Open {
            at,
            focus: Focus::On(handle),
            ring: true,
        };

        let step = "Enter opens it at its first snap point";
        self.run.focus(step, &p.dialog.fixture.trigger_key)?;
        let tree = self.run.key(step, Key::Enter, PLAIN)?;
        self.snaps = self.count(step, &tree, &p.snaps_key)?;
        self.refusals = self.count(step, &tree, &p.refusals_key)?;
        let open = Expected::Open {
            at: first,
            focus: Focus::On(initial),
            ring: true,
        };
        self.expect(step, &tree, open)?;

        self.run.focus("focus the handle", handle)?;
        self.key("the handle's outward arrow", self.outward(), at(1), 1)?;
        self.key("End", Key::End, at(last), u64::from(last != 1))?;
        self.key(
            "the outward arrow at the largest",
            self.outward(),
            at(last),
            0,
        )?;
        self.key("Home", Key::Home, at(first), 1)?;
        self.key(
            "the inward arrow at the smallest",
            self.inward(),
            at(first),
            0,
        )?;
        self.key("Space on the handle", Key::Text(" ".into()), at(1), 1)?;
        let next = (1 + 1) % p.extents.len();
        self.key("Enter on the handle", Key::Enter, at(next), 1)?;
        let back = u64::from(next != first);
        self.key("Home again", Key::Home, at(first), back)?;

        let rests = |at| Expected::Open {
            at,
            focus: Focus::Drawer,
            ring: false,
        };
        let gap = p.extents[1] - p.extents[0];
        self.drag(
            "a short drag toward the edge snaps back",
            self.toward(20.0),
            rests(first),
            0,
        )?;
        self.drag(
            "a slow drag out to the next snap point settles there",
            self.toward(-gap * 0.9),
            rests(1),
            1,
        )?;
        self.drag_across("a drag across the axis moves nothing", self.across(80.0), 1)?;
        self.drag(
            "a slow drag back settles on the first again",
            self.toward(gap * 0.9),
            rests(first),
            1,
        )?;

        let toggle = p.dialog.refuse_toggle.as_deref().unwrap_or_default();
        self.run.focus("focus the refusal toggle", toggle)?;
        self.run.space("turn refusal on")?;
        let past = p.extents[0] + 40.0;
        self.refusals += 1;
        self.drag(
            "a swipe the app refuses comes back",
            self.toward(past),
            rests(first),
            0,
        )?;
        self.run.focus("focus the refusal toggle", toggle)?;
        self.run.space("turn refusal off")?;

        self.run.focus("focus the handle again", handle)?;
        self.key("End before closing", Key::End, at(last), 1)?;
        let closed = Expected::Closed { ring: true };
        self.key("Escape closes it at its largest", Key::Escape, closed, 0)?;
        self.open("it opens again at its first snap point, not where it closed")?;

        let flick = self.toward(p.extents[0].min(80.0));
        let gone = Expected::Closed { ring: false };
        let (moves, seconds) = (FLING_MOVES, FLING_SECONDS);
        let step = "a short fast flick toward the edge dismisses it";
        self.fling(step, flick, moves, seconds)?;
        self.open("reopen for a short flick")?;
        let nudge = self.toward(NUDGE_POINTS);
        let (moves, seconds) = (NUDGE_MOVES, NUDGE_SECONDS);
        let step = "a flick toward the edge that projects short of it still dismisses it";
        self.fling(step, nudge, moves, seconds)?;
        self.open("reopen for a slow swipe")?;
        let slow = self.toward(p.extents[0] * 0.6 + 4.0);
        self.drag(
            "a slow drag past half its smallest snap point dismisses it",
            slow,
            gone,
            0,
        )
    }

    fn open(&mut self, step: &str) -> Result<Value, PatternError> {
        let f = &self.p.dialog.fixture;
        self.run.focus(step, &f.trigger_key)?;
        let tree = self.run.key(step, Key::Enter, PLAIN)?;
        let focus = Focus::On(self.p.dialog.initial_focus.as_str());
        let open = Expected::Open {
            at: 0,
            focus,
            ring: true,
        };
        self.expect(step, &tree, open)?;
        Ok(tree)
    }

    fn key(
        &mut self,
        step: &str,
        key: Key,
        then: Expected<'_>,
        snaps: u64,
    ) -> Result<(), PatternError> {
        let tree = self.run.key(step, key, PLAIN)?;
        self.snaps += snaps;
        self.expect(step, &tree, then)
    }

    fn drag(
        &mut self,
        step: &str,
        by: (f32, f32),
        then: Expected<'_>,
        snaps: u64,
    ) -> Result<(), PatternError> {
        let held = self.hold(step, by, slow_moves(by), SLOW_SECONDS)?;
        self.let_go(step, held, SLOW_SECONDS, then, snaps)
    }

    fn drag_across(&mut self, step: &str, by: (f32, f32), at: usize) -> Result<(), PatternError> {
        let held = self.hold(step, by, slow_moves(by), SLOW_SECONDS)?;
        let tree = self.run.settle(step)?;
        let shown = self.p.extents[at];
        self.run.check(
            &format!("{step}: it shows {shown} points while the pointer is down"),
            Some(shown),
            self.drawn(&tree),
        )?;
        let rests = Expected::Open {
            at,
            focus: Focus::Drawer,
            ring: false,
        };
        self.let_go(step, held, SLOW_SECONDS, rests, 0)
    }

    fn fling(
        &mut self,
        step: &str,
        by: (f32, f32),
        moves: usize,
        seconds: f64,
    ) -> Result<(), PatternError> {
        let held = self.hold(step, by, moves, seconds)?;
        self.let_go(step, held, seconds, Expected::Closed { ring: false }, 0)
    }

    fn hold(
        &mut self,
        step: &str,
        (dx, dy): (f32, f32),
        moves: usize,
        interval: f64,
    ) -> Result<(f32, f32), PatternError> {
        let tree = self.run.settle(step)?;
        let grip = self.run.keyed(step, &tree, &self.p.grip_key)?;
        let (x, y) = middle(bounds(grip));
        let rt = &mut *self.run.rt;
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.frame(interval);
        for i in 1..=moves {
            let t = i as f32 / moves as f32;
            rt.pointer_move(x + dx * t, y + dy * t);
            rt.frame(interval);
        }
        Ok((x + dx, y + dy))
    }

    fn let_go(
        &mut self,
        step: &str,
        (x, y): (f32, f32),
        interval: f64,
        then: Expected<'_>,
        snaps: u64,
    ) -> Result<(), PatternError> {
        self.run.rt.pointer_up(x, y);
        self.run.rt.frame(interval);
        let tree = self.run.settle(step)?;
        self.snaps += snaps;
        self.expect(step, &tree, then)
    }

    fn expect(
        &mut self,
        step: &str,
        tree: &Value,
        expected: Expected<'_>,
    ) -> Result<(), PatternError> {
        let p = self.p;
        let title = p.dialog.title.as_str();
        let dialogs = all(tree, |n| n["role"] == DIALOG && n["name"] == title);
        let (at, focus, ring) = match expected {
            Expected::Closed { ring } => {
                self.run
                    .check(&format!("{step}: no drawer"), 0, dialogs.len())?;
                self.run
                    .trigger(step, tree, &p.dialog.fixture, "collapsed")?;
                return self.run.focused(step, &p.dialog.fixture.trigger_key, ring);
            }
            Expected::Open { at, focus, ring } => (at, focus, ring),
        };
        self.run.check(
            &format!("{step}: one drawer named {title}"),
            1,
            dialogs.len(),
        )?;
        let dialog = dialogs[0];
        self.run.check(
            &format!("{step}: the drawer is modal"),
            true,
            states(dialog).contains(&"modal"),
        )?;
        self.run.check(
            &format!("{step}: described by its description"),
            p.dialog.description.as_deref(),
            dialog["description"].as_str(),
        )?;
        let shown = self.shown(dialog);
        let rests = self.p.extents[at];
        self.run.check(
            &format!("{step}: it shows {rests} points from its edge"),
            rests,
            shown,
        )?;
        let handle = self.run.keyed(step, tree, &p.handle_key)?;
        let read = (
            handle["role"].as_str().unwrap_or_default(),
            handle["name"].as_str().unwrap_or_default(),
            handle["controls"].clone(),
        );
        let controls = Value::Array(vec![dialog["key"].clone()]);
        self.run.check(
            &format!("{step}: the handle is a button named and controlling the drawer"),
            (BUTTON, p.handle_name.as_str(), controls),
            read,
        )?;
        let snaps = self.count(step, tree, &p.snaps_key)?;
        self.run.check(
            &format!("{step}: snap point changes the app heard"),
            self.snaps,
            snaps,
        )?;
        let refusals = self.count(step, tree, &p.refusals_key)?;
        self.run.check(
            &format!("{step}: refused dismissals"),
            self.refusals,
            refusals,
        )?;
        let drawer = dialog["key"].as_str().unwrap_or_default();
        let focus = match focus {
            Focus::On(key) => key,
            Focus::Drawer => drawer,
        };
        self.run.focused(step, focus, ring)
    }

    fn drawn(&self, tree: &Value) -> Option<f32> {
        let title = self.p.dialog.title.as_str();
        let dialogs = all(tree, |n| n["role"] == DIALOG && n["name"] == title);
        dialogs.first().map(|dialog| self.shown(dialog))
    }

    fn shown(&self, dialog: &Value) -> f32 {
        let [x, y, w, h] = bounds(dialog);
        let shown = match self.p.edge {
            DrawerEdge::Top => y + h,
            DrawerEdge::Bottom => self.p.room - y,
            DrawerEdge::Left => x + w,
            DrawerEdge::Right => self.p.room - x,
        };
        (shown * 10.0).round() / 10.0
    }

    fn count(&mut self, step: &str, tree: &Value, key: &str) -> Result<u64, PatternError> {
        self.run.presses(step, tree, key)
    }

    fn toward(&self, distance: f32) -> (f32, f32) {
        match self.p.edge {
            DrawerEdge::Top => (0.0, -distance),
            DrawerEdge::Bottom => (0.0, distance),
            DrawerEdge::Left => (-distance, 0.0),
            DrawerEdge::Right => (distance, 0.0),
        }
    }

    fn across(&self, distance: f32) -> (f32, f32) {
        match self.p.edge {
            DrawerEdge::Top | DrawerEdge::Bottom => (distance, 2.0),
            DrawerEdge::Left | DrawerEdge::Right => (2.0, distance),
        }
    }

    fn outward(&self) -> Key {
        match self.p.edge {
            DrawerEdge::Top => Key::Down,
            DrawerEdge::Bottom => Key::Up,
            DrawerEdge::Left => Key::Right,
            DrawerEdge::Right => Key::Left,
        }
    }

    fn inward(&self) -> Key {
        match self.p.edge {
            DrawerEdge::Top => Key::Up,
            DrawerEdge::Bottom => Key::Down,
            DrawerEdge::Left => Key::Left,
            DrawerEdge::Right => Key::Right,
        }
    }
}

fn slow_moves((dx, dy): (f32, f32)) -> usize {
    (dx.abs().max(dy.abs()) / SLOW_STEP).ceil().max(1.0) as usize
}
