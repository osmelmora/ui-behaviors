use rune::{ElementInfo, Key, KeyEvent, Runtime, WheelEvent};

use super::overlay::{PLAIN, PatternRun};
use super::{ExpectedOrientation, FRAME, PatternError, PatternReport};

/// Inside the edge zone, 48 points in vercel and in Rune, or a third of a shorter area.
const NEAR: f32 = 8.0;
/// How far from the area's middle the drag rests, clear of both edge zones of the shortest area.
const REST: f32 = 12.0;
/// Past the threshold of 3 points.
const PAST_THRESHOLD: f32 = 6.0;
const SHORTEST_AREA: f32 = 100.0;
const HELD_FRAMES: usize = 20;
/// Rounds a span or a box to its step.
const TOLERANCE: f32 = 1.0;
const STILL_FRAMES: usize = 20;
/// Twenty thousand points at the 900 a second Rune scrolls by.
const FRAMES_TO_THE_END: usize = 1400;

/// A drag in a scroll area, by vercel's `createAutoScroll`: held near an edge it scrolls what is
/// out of view under it. The check drags toward the area's end and back, and reads where the
/// elements are drawn.
///
/// The content overflows the area by more than half the area, with the area at its start and
/// [`press_key`](Self::press_key) in view. The area turns scrolling on at least
/// [`DragAutoScroll`](rune::DragAutoScroll)'s way: within 8 points of its edge and not in its
/// middle third. Expected values come from here and vercel's source, never from `ui-behaviors`.
///
/// The area has 1,400 frames to scroll to its end, so it needs a speed near Rune's default and at
/// most some 20,000 points to scroll.
///
/// It leaves out a drag past the area's edge, where Rune stops and vercel scrolls on.
#[derive(Clone, Debug)]
pub struct EdgeScrollPattern {
    /// The scroll area, at least 100 points long.
    pub area_key: String,
    /// What the pointer presses, in the middle of the part in view: an item's handle, or a
    /// surface with nothing of its own there.
    pub press_key: String,
    /// What the widget draws under the pointer during the drag, whose edge toward the area's end
    /// stays as far from the pointer as it was: the copy of an item, an item, a thumb, a box
    /// resized by that edge or a rectangle drawn toward it.
    pub follows_key: String,
    /// The item the drag moves once the pointer travels 3 points: released, it lands no more than
    /// half its length from the pointer, as a list gives it the nearest place, and Escape puts it
    /// back. `None` for a drag that moves none, such as a lasso's, and for an area's thumb, which
    /// the press moves.
    pub item_key: Option<String>,
    /// The axis the area scrolls along.
    pub orientation: ExpectedOrientation,
    /// The window lays out right to left, so a horizontal area's end is on its left.
    pub rtl: bool,
}

pub(super) fn check<S: 'static>(
    rt: &mut Runtime<S>,
    p: &EdgeScrollPattern,
) -> Result<PatternReport, PatternError> {
    let mut c = EdgeCheck::new(rt, p)?;
    c.drag_to_the_end_and_back()?;
    if let Some(item) = &p.item_key {
        c.escape(item)?;
        c.shaky_click()?;
    }
    c.run.report.result()
}

struct EdgeCheck<'a, 'p, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'p EdgeScrollPattern,
    /// Points from the window's start to the area's, along the axis toward its end, and to its
    /// end.
    area: [f32; 2],
    /// The pointer across the axis, where the press was.
    across: f32,
    /// How far the content scrolls, as a wheel finds it.
    furthest: f32,
}

impl<'a, 'p, S: 'static> EdgeCheck<'a, 'p, S> {
    fn new(rt: &'a mut Runtime<S>, p: &'p EdgeScrollPattern) -> Result<Self, PatternError> {
        let mut c = EdgeCheck {
            run: PatternRun::new(rt),
            p,
            area: [0.0; 2],
            across: 0.0,
            furthest: 0.0,
        };
        c.frames(STILL_FRAMES);
        c.area = c.span("fixture", &p.area_key)?;
        let long = c.area[1] - c.area[0];
        c.run.check(
            "fixture: the area is at least 100 points long",
            true,
            long >= SHORTEST_AREA,
        )?;
        let start = c.scrolled("fixture")?;
        c.furthest = c.wheel("fixture: wheel to the end", f32::MAX)? - start;
        c.run.check(
            "fixture: the content overflows the area by more than half the area",
            true,
            c.furthest > long / 2.0,
        )?;
        let back = c.wheel("fixture: wheel back to the start", f32::MIN)?;
        c.run
            .check("fixture: the area starts at its start", start, back)?;
        Ok(c)
    }

    fn vertical(&self) -> bool {
        self.p.orientation == ExpectedOrientation::Vertical
    }

    /// 1 while the area's end is toward larger window points, -1 right to left along a row.
    fn forward(&self) -> f32 {
        match !self.vertical() && self.p.rtl {
            true => -1.0,
            false => 1.0,
        }
    }

    fn element(&mut self, step: &str, key: &str) -> Result<ElementInfo, PatternError> {
        let mut drawn = (self.run.rt.elements().into_iter())
            .filter(|e| e.key.as_deref() == Some(key) && !e.exiting);
        let found = drawn.next();
        self.run
            .check(&format!("{step}: {key} is drawn"), true, found.is_some())?;
        Ok(found.expect("checked"))
    }

    /// Where the rect starts and ends along the axis, in points toward the area's end.
    fn along(&self, [x, y, w, h]: [f32; 4]) -> [f32; 2] {
        match (self.vertical(), self.forward() < 0.0) {
            (true, _) => [y, y + h],
            (false, false) => [x, x + w],
            (false, true) => [-x - w, -x],
        }
    }

    fn span(&mut self, step: &str, key: &str) -> Result<[f32; 2], PatternError> {
        let rect = self.element(step, key)?.rect;
        Ok(self.along(rect))
    }

    /// How far the content has scrolled toward its end, as what the drag presses rides it.
    fn scrolled(&mut self, step: &str) -> Result<f32, PatternError> {
        let key = self.p.press_key.clone();
        let [x, y] = self.element(step, &key)?.scrolled;
        Ok(match self.vertical() {
            true => y,
            false => x * self.forward(),
        })
    }

    fn at(&self, along: f32) -> (f32, f32) {
        match self.vertical() {
            true => (self.across, along),
            false => (along * self.forward(), self.across),
        }
    }

    fn frames(&mut self, count: usize) {
        for _ in 0..count {
            self.run.rt.frame(FRAME);
        }
    }

    /// Wheels `by` points toward the end over the area's middle and gives where that leaves the
    /// content.
    fn wheel(&mut self, step: &str, by: f32) -> Result<f32, PatternError> {
        let key = self.p.area_key.clone();
        let area = self.element(step, &key)?.rect;
        let (x, y) = (area[0] + area[2] / 2.0, area[1] + area[3] / 2.0);
        let by = by.clamp(-1e6, 1e6) * self.forward();
        let (dx, dy) = match self.vertical() {
            true => (0.0, -by),
            false => (-by, 0.0),
        };
        self.run.hover_at((x, y));
        let wheel = WheelEvent::new(dx, dy).at(x, y);
        self.run.rt.wheel_event(wheel);
        self.until_still(step)
    }

    fn until_still(&mut self, step: &str) -> Result<f32, PatternError> {
        let (mut at, mut still) = (self.scrolled(step)?, 0);
        for _ in 0..FRAMES_TO_THE_END {
            self.frames(1);
            let now = self.scrolled(step)?;
            still = if now == at { still + 1 } else { 0 };
            at = now;
            if still == STILL_FRAMES {
                return Ok(at);
            }
        }
        Err(PatternError::DidNotSettle {
            step: step.to_owned(),
        })
    }

    fn holds_still(&mut self, step: &str) -> Result<(), PatternError> {
        let before = self.scrolled(step)?;
        self.frames(STILL_FRAMES);
        let after = self.scrolled(step)?;
        let step = format!("{step}: the content holds still");
        self.run.check(&step, before, after)
    }

    /// Presses what the drag starts on and gives where, along the axis.
    fn press(&mut self, step: &str) -> Result<f32, PatternError> {
        let key = self.p.press_key.clone();
        let [x, y, w, h] = self.element(step, &key)?.visible;
        self.run.check(
            &format!("{step}: {key} is in view"),
            true,
            w > 0.0 && h > 0.0,
        )?;
        let (x, y) = (x + w / 2.0, y + h / 2.0);
        self.across = if self.vertical() { x } else { y };
        self.run.hover_at((x, y));
        self.run.rt.pointer_down(x, y);
        self.frames(2);
        Ok(match self.vertical() {
            true => y,
            false => x * self.forward(),
        })
    }

    fn drag(&mut self, from: f32, to: f32) {
        for part in 1..=4 {
            let (x, y) = self.at(from + (to - from) * part as f32 / 4.0);
            self.run.rt.pointer_move(x, y);
            self.frames(1);
        }
    }

    /// From the pointer at `pointer` to the edge of what the widget draws under it.
    fn reach(&mut self, step: &str, pointer: f32) -> Result<f32, PatternError> {
        let key = self.p.follows_key.clone();
        Ok(self.span(step, &key)?[1] - pointer)
    }

    fn follows(
        &mut self,
        step: &str,
        pointer: f32,
        reach: f32,
        behind: f32,
    ) -> Result<(), PatternError> {
        let now = self.reach(step, pointer)?;
        let off = (now - reach).abs();
        let key = &self.p.follows_key;
        let step = format!("{step}: {key} stays as far from the pointer, {off} off");
        self.run.check(&step, true, off <= behind + TOLERANCE)
    }

    fn drag_to_the_end_and_back(&mut self) -> Result<(), PatternError> {
        let [start, end] = self.area;
        let from = self.press("press")?;
        let center = (start + end) / 2.0;
        // Past the center, unless the press is there: a lasso's rectangle goes toward the end.
        let middle = match (center + REST - from).abs() < PAST_THRESHOLD {
            true => center - REST,
            false => center + REST,
        };
        let step = "drag to the middle";
        self.drag(from, middle);
        self.frames(2);
        let reach = self.reach(step, middle)?;
        self.holds_still(step)?;

        let step = "hold near the end";
        let near = end - NEAR;
        self.drag(middle, near);
        let first = self.scrolled(step)?;
        let mut at = first;
        for _ in 0..HELD_FRAMES {
            self.frames(1);
            let now = self.scrolled(step)?;
            self.follows(step, near, reach, (now - at).abs())?;
            at = now;
        }
        let what = format!("{step}: a still pointer scrolls on toward the end");
        self.run.check(&what, true, at > first)?;

        let step = "back to the middle";
        self.drag(near, middle);
        self.frames(2);
        self.holds_still(step)?;
        self.follows(step, middle, reach, 0.0)?;

        let step = "hold near the start";
        let first = self.scrolled(step)?;
        self.drag(middle, start + NEAR);
        self.frames(HELD_FRAMES);
        let back = self.scrolled(step)?;
        let what = format!("{step}: the content scrolls back toward the start");
        self.run.check(&what, true, back < first)?;

        let step = "hold near the end again";
        self.drag(start + NEAR, near);
        let furthest = self.until_still(step)?;
        let what = format!("{step}: the content scrolls to its end and no further");
        self.run
            .check(&what, self.furthest.round(), furthest.round())?;

        let step = "release in the middle";
        self.drag(near, middle);
        let (x, y) = self.at(middle);
        self.run.rt.pointer_up(x, y);
        self.holds_still(step)?;
        if let Some(item) = self.p.item_key.clone() {
            let [from, to] = self.span(step, &item)?;
            let beside = (to - from) / 2.0 + TOLERANCE;
            let lands = from - beside <= middle && middle <= to + beside;
            let what = format!("{step}: {item}, from {from} to {to}, lands at {middle}");
            self.run.check(&what, true, lands)?;
        }
        Ok(())
    }

    /// Drags toward the start, since the release before left the area at its end.
    fn escape(&mut self, item: &str) -> Result<(), PatternError> {
        let step = "Escape near the start";
        let before = self.span(step, item)?[1] + self.scrolled(step)?;
        let from = self.press(step)?;
        self.drag(from, self.area[0] + NEAR);
        self.frames(HELD_FRAMES);
        self.run.rt.key(KeyEvent {
            key: Key::Escape,
            mods: PLAIN,
        });
        self.holds_still(step)?;
        let (x, y) = self.at(self.area[0] + NEAR);
        self.run.rt.pointer_up(x, y);
        self.frames(2);
        let after = self.span(step, item)?[1] + self.scrolled(step)?;
        let what = format!("{step}: {item} is back where it was in the content");
        self.run.check(&what, before.round(), after.round())
    }

    /// A drag scrolls only once it passes the threshold, as vercel's starts then.
    fn shaky_click(&mut self) -> Result<(), PatternError> {
        let step = "a press near the end that shakes a point";
        let key = self.p.press_key.clone();
        let [from, to] = self.span(step, &key)?;
        let near = self.area[1] - 2.0 * NEAR;
        self.wheel(step, (from + to) / 2.0 - near)?;
        let at = self.press(step)?;
        self.drag(at, at + 1.0);
        self.holds_still(step)?;
        let (x, y) = self.at(at + 1.0);
        self.run.rt.pointer_up(x, y);
        self.frames(2);
        Ok(())
    }
}
