use rune::rune_a11y::Action as Ak;
use rune::rune_json::Value;
use rune::{Key, Runtime, WheelEvent};

use super::overlay::{PLAIN, PatternRun};
use super::{PatternError, PatternReport, actions, all, bounds, states};

const LOG: &str = "log";
const BUTTON: &str = "button";
const GLIDE_SECONDS: f64 = 1.0;

/// A log that stays scrolled to its end as lines arrive, by vercel's `createStickToBottom` and
/// its build log and chat examples. The check reads where the log is scrolled the way
/// assistive technology does, from the log's scroll offset and its largest offset.
///
/// The fixture starts following, at its end, with lines that overflow the log by more than its
/// height, and no Tab stop inside it. Expected values come from here and vercel's source, never
/// from `ui-behaviors`.
#[derive(Clone, Debug)]
pub struct StickToBottomPattern {
    /// The log: the scroller that reads as a `log`.
    pub log_key: String,
    /// The log's accessible name, not empty.
    pub name: String,
    /// The jump button, mounted while the log neither follows nor shows its end.
    pub jump_key: String,
    /// The jump button's accessible name, not empty.
    pub jump_name: String,
    /// How far above the end, in points, still counts as at the end: the threshold the log
    /// follows by. Less than the log's height. A scroll of the user's that lands within it
    /// follows, as in vercel, so with 40 points or more, Rune's line, Up leaves the log
    /// following.
    pub threshold: f32,
    /// The Tab stop just before the log. The jump button is the Tab stop just after it.
    pub before_key: String,
    /// A button outside the log that adds one line at its end, for an assistive Click, which
    /// moves no focus.
    pub append_key: String,
    /// A button outside the log that adds lines above its first one, for an assistive Click,
    /// keeping the first line in view where it is even at the log's very top, where Rune
    /// anchors nothing: the app calls [`StickToBottom::prepend`](crate::StickToBottom::prepend)
    /// as it adds them.
    pub older_key: String,
    /// A button outside the log that removes lines from its start, for an assistive Click. The
    /// check presses it right after `older_key`, so it may remove as many lines as that adds,
    /// and fails unless a line is gone.
    pub trim_key: String,
}

pub(super) fn check<S: 'static>(
    rt: &mut Runtime<S>,
    p: &StickToBottomPattern,
) -> Result<PatternReport, PatternError> {
    let mut c = StickCheck::new(rt, p)?;
    c.new_lines_follow()?;
    c.keys_let_go()?;
    c.the_jump_button()?;
    c.a_scroll_up_lets_go()?;
    c.a_wheel_lets_go_before_its_scroll_lands()?;
    c.run.report.result()
}

#[derive(Clone, Copy, Debug)]
struct Scrolled {
    y: f32,
    max: f32,
}

impl Scrolled {
    fn left(self) -> f32 {
        self.max - self.y
    }
}

struct StickCheck<'a, 'p, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'p StickToBottomPattern,
    following: bool,
    focus: String,
}

impl<'a, 'p, S: 'static> StickCheck<'a, 'p, S> {
    fn new(rt: &'a mut Runtime<S>, p: &'p StickToBottomPattern) -> Result<Self, PatternError> {
        let mut run = PatternRun::new(rt);
        run.settle_waits_first = GLIDE_SECONDS;
        run.check("fixture: the log has a name", true, !p.name.is_empty())?;
        run.check(
            "fixture: the jump has a name",
            true,
            !p.jump_name.is_empty(),
        )?;
        run.check(
            "fixture: a threshold of 0 or more",
            true,
            p.threshold >= 0.0,
        )?;
        run.focus("start: focus before the log", &p.before_key)?;
        let tree = run.key("Tab to the log", Key::Tab, PLAIN)?;
        let log = run.keyed("start", &tree, &p.log_key)?;
        let height = bounds(log)[3];
        let at = scrolled(log);
        run.check(
            "fixture: the lines overflow the log by more than its height",
            true,
            at.is_some_and(|at| at.max > height),
        )?;
        run.check(
            "fixture: the threshold is less than the log's height",
            true,
            p.threshold < height,
        )?;
        let mut c = StickCheck {
            run,
            p,
            following: true,
            focus: p.log_key.clone(),
        };
        c.expect("Tab to the log", &tree)?;
        c.at_end("Tab to the log", &tree)?;
        Ok(c)
    }

    fn expect(&mut self, step: &str, tree: &Value) -> Result<Scrolled, PatternError> {
        let p = self.p;
        let log = self.run.keyed(step, tree, &p.log_key)?;
        self.run.check(
            &format!("{step}: the log's role and name"),
            (LOG, p.name.as_str()),
            (
                log["role"].as_str().unwrap_or_default(),
                log["name"].as_str().unwrap_or_default(),
            ),
        )?;
        self.run.check(
            &format!("{step}: the log reads its new lines politely"),
            true,
            states(log).contains(&"live-polite"),
        )?;
        self.run.check(
            &format!("{step}: the log is a Tab stop"),
            true,
            actions(log).contains(&"focus"),
        )?;
        let at = scrolled(log);
        self.run
            .check(&format!("{step}: the log scrolls"), true, at.is_some())?;
        let at = at.unwrap_or(Scrolled { y: 0.0, max: 0.0 });
        let away = !self.following && at.left() > p.threshold;
        let jumps = all(tree, |n| n["key"] == p.jump_key.as_str());
        self.run.check(
            &format!(
                "{step}: a jump button while the log neither follows nor shows its end, {} from it",
                at.left()
            ),
            usize::from(away),
            jumps.len(),
        )?;
        if let Some(jump) = jumps.first() {
            self.run.check(
                &format!("{step}: the jump button's role and name, a Tab stop"),
                (BUTTON, p.jump_name.as_str(), true),
                (
                    jump["role"].as_str().unwrap_or_default(),
                    jump["name"].as_str().unwrap_or_default(),
                    actions(jump).contains(&"focus"),
                ),
            )?;
        }
        let focus = self.focus.clone();
        self.run.focused(step, &focus, true)?;
        Ok(at)
    }

    fn at_end(&mut self, step: &str, tree: &Value) -> Result<(), PatternError> {
        let at = self.scrolled(step, tree)?;
        self.run.check(
            &format!("{step}: scrolled to the end, {} from it", at.left()),
            true,
            at.left() < 0.5,
        )
    }

    fn scrolled(&mut self, step: &str, tree: &Value) -> Result<Scrolled, PatternError> {
        let log = self.run.keyed(step, tree, &self.p.log_key)?;
        Ok(scrolled(log).unwrap_or(Scrolled { y: 0.0, max: 0.0 }))
    }

    fn click(&mut self, step: &str, key: &str) -> Result<Value, PatternError> {
        self.run.rt.accessibility_action(key, Ak::Click, None);
        self.run.rt.frame(super::FRAME);
        self.run.settle(step)
    }

    fn key(&mut self, step: &str, key: Key) -> Result<Value, PatternError> {
        self.run.key(step, key, PLAIN)
    }

    fn landed(&mut self, step: &str, tree: &Value) -> Result<Scrolled, PatternError> {
        let at = self.scrolled(step, tree)?;
        self.following = at.left() <= self.p.threshold;
        self.expect(step, tree)
    }

    fn append(&mut self, step: &str) -> Result<(), PatternError> {
        let tree = self.run.rt.accessibility_json();
        let before = self.scrolled(step, &tree)?;
        let append = self.p.append_key.clone();
        let tree = self.click(step, &append)?;
        let at = self.expect(step, &tree)?;
        if self.following {
            self.at_end(step, &tree)
        } else {
            self.run.check(
                &format!("{step}: the lines in view stay where they were"),
                before.y,
                at.y,
            )
        }
    }

    fn new_lines_follow(&mut self) -> Result<(), PatternError> {
        self.append("a line arrives at the end")?;
        self.append("another line arrives")
    }

    fn keys_let_go(&mut self) -> Result<(), PatternError> {
        let tree = self.run.rt.accessibility_json();
        let before = self.scrolled("Up", &tree)?;
        let tree = self.key("Up on the log", Key::Up)?;
        let at = self.landed("Up on the log", &tree)?;
        self.run
            .check("Up on the log: it scrolled up", true, at.y < before.y)?;
        self.append("a line after Up")?;
        self.older("older lines above")?;
        let trim = self.p.trim_key.clone();
        self.keeps_first_line("lines removed above", &trim, true)?;
        let tree = self.key("End on the log", Key::End)?;
        self.landed("End on the log", &tree)?;
        self.at_end("End on the log", &tree)?;
        self.append("a line after End")?;
        let tree = self.key("Page Up on the log", Key::PageUp)?;
        self.landed("Page Up on the log", &tree)?;
        let tree = self.key("Home on the log", Key::Home)?;
        let at = self.landed("Home on the log", &tree)?;
        self.run.check("Home on the log: at its top", 0.0, at.y)?;
        self.append("a line below while at the top")?;
        self.older("older lines above while at the top")
    }

    fn older(&mut self, step: &str) -> Result<(), PatternError> {
        let older = self.p.older_key.clone();
        self.keeps_first_line(step, &older, false)
    }

    fn keeps_first_line(
        &mut self,
        step: &str,
        button: &str,
        removes: bool,
    ) -> Result<(), PatternError> {
        let tree = self.run.rt.accessibility_json();
        let log = self.run.keyed(step, &tree, &self.p.log_key)?;
        let count = lines(log).len();
        let first = first_line_in_view(log);
        self.run.check(
            &format!("{step}: a keyed line in view"),
            true,
            first.is_some(),
        )?;
        let (line, y) = first.unwrap_or_default();
        let tree = self.click(step, button)?;
        self.expect(step, &tree)?;
        if removes {
            let log = self.run.keyed(step, &tree, &self.p.log_key)?;
            self.run.check(
                &format!("{step}: a line is gone"),
                true,
                lines(log).len() < count,
            )?;
        }
        let moved = all(&tree, |n| n["key"] == line.as_str())
            .first()
            .map(|n| bounds(n)[1]);
        self.run.check(
            &format!("{step}: {line} stays where it was"),
            Some(y),
            moved,
        )
    }

    fn the_jump_button(&mut self) -> Result<(), PatternError> {
        let tree = self.key("Tab to the jump button", Key::Tab)?;
        self.focus = self.p.jump_key.clone();
        self.expect("Tab to the jump button", &tree)?;
        let tree = self.key("Enter on the jump button", Key::Enter)?;
        self.following = true;
        self.focus = self.p.log_key.clone();
        self.expect("Enter on the jump button", &tree)?;
        self.at_end("Enter on the jump button", &tree)?;
        self.append("a line after the jump")
    }

    fn a_scroll_up_lets_go(&mut self) -> Result<(), PatternError> {
        let step = "a scroll up over the log that no handler hears";
        let tree = self.run.rt.accessibility_json();
        let log = self.run.keyed(step, &tree, &self.p.log_key)?;
        let [x, y, w, h] = bounds(log);
        let (x, y) = (x + w / 2.0, y + h / 2.0);
        self.run.hover_at((x, y));
        self.run.rt.wheel(x, y, h);
        self.run.rt.frame(super::FRAME);
        let tree = self.run.settle(step)?;
        self.landed(step, &tree)?;
        self.append("a line below after the scroll")?;
        let tree = self.key("Tab to the jump button again", Key::Tab)?;
        self.focus = self.p.jump_key.clone();
        self.expect("Tab to the jump button again", &tree)?;
        let tree = self.key("Space on the jump button", Key::Text(" ".into()))?;
        self.following = true;
        self.focus = self.p.log_key.clone();
        self.expect("Space on the jump button", &tree)?;
        self.at_end("Space on the jump button", &tree)?;
        self.append("a line after Space")
    }

    fn a_wheel_lets_go_before_its_scroll_lands(&mut self) -> Result<(), PatternError> {
        let step = "a wheel turned up over the log as a line arrives";
        let tree = self.run.rt.accessibility_json();
        let log = self.run.keyed(step, &tree, &self.p.log_key)?;
        let before = scrolled(log).unwrap_or(Scrolled { y: 0.0, max: 0.0 });
        let [x, y, w, h] = bounds(log);
        let (x, y) = (x + w / 2.0, y + h / 2.0);
        self.run.hover_at((x, y));
        self.run.rt.wheel_event(WheelEvent::new(0.0, h).at(x, y));
        self.run
            .rt
            .accessibility_action(&self.p.append_key, Ak::Click, None);
        self.run.rt.frame(super::FRAME);
        let tree = self.run.settle(step)?;
        self.following = false;
        let at = self.expect(step, &tree)?;
        self.run.check(
            &format!("{step}: the line stays below where the wheel left the log"),
            before.y - h,
            at.y,
        )
    }
}

/// The log's lines: its keyed nodes with no children.
fn lines(log: &Value) -> Vec<&Value> {
    all(log, |n| {
        n["key"].is_string() && n["children"].as_array().is_none()
    })
}

fn first_line_in_view(log: &Value) -> Option<(String, f32)> {
    let top = bounds(log)[1];
    lines(log)
        .into_iter()
        .map(|n| {
            (
                n["key"].as_str().unwrap_or_default().to_owned(),
                bounds(n)[1],
            )
        })
        .filter(|&(_, y)| y >= top - 0.5)
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

fn scrolled(log: &Value) -> Option<Scrolled> {
    let scroll = log["scroll"].as_array()?;
    Some(Scrolled {
        y: scroll.get(1)?.as_f64()? as f32,
        max: scroll.get(2)?.as_f64()? as f32,
    })
}
