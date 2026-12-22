use rune::rune_json::Value;
use rune::{Key, KeyEvent, Runtime};

use super::overlay::PLAIN;
use super::{FRAME, PatternError, PatternReport, actions, all, states};

const REGION: &str = "region";
const LIST_ITEM: &str = "list-item";
const BUTTON: &str = "button";
const STATUS: &str = "status";
const SHORTCUT: &str = "F6";
const VERCEL_LONGEST_BATCH_WAIT: f64 = 0.4;
const VERCEL_DEFAULT_LIFETIME: f64 = 5.0;
const TIMED_CHANGE_LAG: f64 = 3.0 * FRAME;
const READ_WAIT: f64 = VERCEL_LONGEST_BATCH_WAIT + TIMED_CHANGE_LAG;
const APART: f64 = 0.3;
const OUTLASTS_THE_DEFAULT: f64 = 2.0 * VERCEL_DEFAULT_LIFETIME;
const RUNS_BEFORE_THE_HOLD: f64 = 0.5;
const TIMEOUT: &str = "Timeout";
const CLOSE: &str = "Close";
const ESCAPE: &str = "Escape";
const ACTION: &str = "Action";

/// A toaster's region and the toasts its app can show, each from a button on the page.
///
/// The check shows every toast alone and checks its role, name, description, focus and
/// buttons, what a reader hears and how, when it closes on its own, what Escape does, and what
/// each button does when the pointer, Space or Enter presses it: whether the app's action ran
/// and whether the toast closed. For every close it drives, it checks the reason the app heard,
/// and that the app heard no other close and ran no other action. It holds the first toast's time
/// with the pointer over the toasts, after a press there too, focus F6 moves into them, a hidden
/// window and an inactive window, and goes on with the time left after each. It shows two toasts in
/// one frame and hears those that show once together, newest first. Wherever toasts stack, only the
/// newest [`ToasterPattern::max_visible`] show, newest first, and one coming back into view is not
/// read again. F6 moves focus onto the toast, and Tab from there reaches each of its buttons, as
/// each of vercel's toast buttons is a Tab stop. When a focused toast closes, focus goes to the
/// next shown toast, else the one before, else back where it came from. After every frame it checks
/// every shown toast and the region, and records every reading.
///
/// Expected values come from here and vercel's toast, never from `ui-behaviors`.
#[derive(Clone, Debug)]
pub struct ToasterPattern {
    /// The region's key.
    pub region_key: String,
    /// The region's name while it holds toasts, "Notifications" unless the app names it.
    pub region_name: String,
    /// How many toasts show at once.
    pub max_visible: usize,
    /// The toasts, more than [`ToasterPattern::max_visible`] of them. Toasts 0 and 1 are
    /// dismissible, read politely and close on their own after at least 3 s. At least one toast
    /// is read assertively. Every toast that closes on its own lives longer than 0.3 s for each
    /// toast in the list plus 1 s, so the stack can overflow before any closes, and each has a
    /// close button or is dismissible. Among their buttons are an action that closes its toast,
    /// an action that does not, and a close button.
    pub toasts: Vec<ExpectedToast>,
    /// A keyed element away from the region, to rest the pointer on.
    pub away_key: String,
    /// An element named by how many times the app's action callback ran. It is not a live
    /// region, so a reader hears only the toasts, as in vercel.
    pub actions_key: String,
    /// An element named by the reason the app's dismiss callback heard for each close, oldest
    /// first, each the `Debug` name of its [`Reason`](ui_behaviors::toast::Reason), separated by
    /// spaces. It is not a live region.
    pub dismissals_key: String,
}

/// A toast as the user should meet it.
#[derive(Clone, Debug)]
pub struct ExpectedToast {
    /// A focusable button on the page whose press shows the toast. Pressed again after the
    /// toast closed, it shows the toast anew.
    pub trigger_key: String,
    /// The toast's element key.
    pub key: String,
    /// Its title: its name, and the first words read.
    pub title: String,
    /// Its description: what describes it, read after the title.
    pub description: Option<String>,
    /// Whether it is read assertively, as an error is.
    pub assertive: bool,
    /// Seconds it shows while nothing holds it, `None` for one that stays until dismissed.
    pub lifetime: Option<f64>,
    /// Whether Escape on it closes it.
    pub dismissible: bool,
    /// Its action button.
    pub action: Option<ExpectedToastButton>,
    /// Its close button, which closes it.
    pub close: Option<ExpectedToastButton>,
}

/// A button in a toast.
#[derive(Clone, Debug)]
pub struct ExpectedToastButton {
    /// Its key.
    pub key: String,
    /// Its name.
    pub name: String,
    /// Whether pressing it closes the toast.
    pub closes: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct Heard {
    words: String,
    assertive: bool,
}

#[derive(Clone, Copy, Debug)]
enum Press {
    Pointer,
    Space,
    Enter,
}

pub(super) fn check<S: 'static>(
    rt: &mut Runtime<S>,
    p: &ToasterPattern,
) -> Result<PatternReport, PatternError> {
    assert!(p.toasts.len() > p.max_visible, "more toasts than show");
    let actions = p.toasts.iter().filter_map(|t| t.action.as_ref());
    let (closing, staying): (Vec<_>, Vec<_>) = actions.partition(|action| action.closes);
    assert!(!closing.is_empty(), "an action that closes its toast");
    assert!(!staying.is_empty(), "an action that does not");
    assert!(p.toasts.iter().any(|t| t.close.is_some()), "a close button");
    let mut check = Check {
        rt,
        p,
        report: PatternReport {
            assertions: 0,
            unsupported: Vec::new(),
        },
        clock: 0.0,
        announcer: None,
        heard: Vec::new(),
        step: "at rest".into(),
        closes_seen: 0,
        actions_seen: 0,
    };
    check.run()?;
    Ok(check.report)
}

struct Check<'a, S: 'static> {
    rt: &'a mut Runtime<S>,
    p: &'a ToasterPattern,
    report: PatternReport,
    clock: f64,
    announcer: Option<Heard>,
    heard: Vec<Heard>,
    step: String,
    closes_seen: usize,
    actions_seen: u64,
}

type Step<T = ()> = Result<T, PatternError>;

impl<S: 'static> Check<'_, S> {
    fn run(&mut self) -> Step {
        self.frames(READ_WAIT)?;
        self.listed("at rest", &[])?;
        self.hears("at rest", &[])?;
        let (closes, actions) = self.app_log("at rest")?;
        (self.closes_seen, self.actions_seen) = (closes.len(), actions);
        for at in 0..self.p.toasts.len() {
            self.alone(at)?;
        }
        self.held_by_hover()?;
        self.held_by_a_press()?;
        self.held_by_focus()?;
        self.held_by_the_window(true)?;
        self.held_by_the_window(false)?;
        self.focus_after_close()?;
        self.together()?;
        self.overflow()?;
        self.app_heard("at the end", &[], 0)
    }

    fn toast(&self, at: usize) -> &ExpectedToast {
        &self.p.toasts[at]
    }

    fn show_alone(&mut self, at: usize) -> Step {
        let t = self.toast(at).clone();
        self.press(&format!("show {}", t.key), &t.trigger_key)?;
        self.frames(READ_WAIT)?;
        self.listed(&format!("{} shown", t.key), &[at])?;
        self.hears(&format!("{} shown", t.key), &[words(&t)])
    }

    fn alone(&mut self, at: usize) -> Step {
        let t = self.toast(at).clone();
        let shown_at = self.clock;
        self.show_alone(at)?;
        match t.lifetime {
            Some(lifetime) => {
                self.frames_until(shown_at + lifetime - TIMED_CHANGE_LAG)?;
                self.listed(&format!("{} before its time", t.key), &[at])?;
                self.frames_until(shown_at + lifetime + TIMED_CHANGE_LAG)?;
                self.listed(&format!("{} after its time", t.key), &[])?;
                self.app_heard(&format!("{} after its time", t.key), &[TIMEOUT], 0)?;
            }
            None => {
                self.frames(OUTLASTS_THE_DEFAULT)?;
                self.listed(&format!("{} stays", t.key), &[at])?;
                self.close_by_hand(at)?;
            }
        }
        self.hears(&format!("{} closed", t.key), &[])?;
        self.tab_through(at)?;
        let buttons = [(&t.action, ACTION, 1), (&t.close, CLOSE, 0)];
        for (button, reason, runs) in buttons {
            let Some(button) = button else { continue };
            for how in [Press::Pointer, Press::Space, Press::Enter] {
                self.show_alone(at)?;
                let step = format!("{} pressed by {how:?}", button.key);
                self.activate(&step, &button.key, how)?;
                let left: &[usize] = if button.closes { &[] } else { &[at] };
                self.listed(&step, left)?;
                let closes: &[&str] = if button.closes { &[reason] } else { &[] };
                self.app_heard(&step, closes, runs)?;
                if !button.closes {
                    self.close_by_hand(at)?;
                }
            }
        }
        if !t.dismissible {
            let step = "Escape on a toast that is not dismissible";
            self.show_alone(at)?;
            self.focus(&t.key)?;
            self.key(step, Key::Escape)?;
            self.listed(step, &[at])?;
            self.app_heard(step, &[], 0)?;
            self.close_by_hand(at)?;
        }
        self.hears(&format!("{} done", t.key), &[])
    }

    fn tab_through(&mut self, at: usize) -> Step {
        let t = self.toast(at).clone();
        let mut buttons: Vec<String> = [&t.action, &t.close]
            .into_iter()
            .flatten()
            .map(|button| button.key.clone())
            .collect();
        if buttons.is_empty() {
            return Ok(());
        }
        self.show_alone(at)?;
        let step = format!("{}: F6, then Tab through its buttons", t.key);
        self.key(&step, Key::Function(6))?;
        self.focused(&step, &t.key)?;
        let mut reached = Vec::new();
        for _ in 0..buttons.len() {
            self.key(&step, Key::Tab)?;
            reached.extend(self.focus_now());
        }
        buttons.sort();
        reached.sort();
        self.check(
            &format!("{step}: the buttons Tab reached"),
            buttons,
            reached,
        )?;
        self.close_by_hand(at)
    }

    fn close_by_hand(&mut self, at: usize) -> Step {
        let t = self.toast(at).clone();
        let step = format!("{} closed by hand", t.key);
        let reason = match &t.close {
            Some(close) => {
                self.press(&step, &close.key)?;
                CLOSE
            }
            None => {
                self.focus(&t.key)?;
                self.key(&step, Key::Escape)?;
                ESCAPE
            }
        };
        self.frames(FRAME)?;
        let rest: Vec<usize> = self.shown_now()?.into_iter().filter(|&i| i != at).collect();
        self.listed(&step, &rest)?;
        self.app_heard(&step, &[reason], 0)
    }

    fn held(
        &mut self,
        what: &str,
        hold: impl FnOnce(&mut Self) -> Step,
        release: impl FnOnce(&mut Self) -> Step,
    ) -> Step {
        let lifetime = self.toast(0).lifetime.expect("toast 0 closes on its own");
        let shown_at = self.clock;
        self.show_alone(0)?;
        self.frames_until(shown_at + RUNS_BEFORE_THE_HOLD)?;
        hold(self)?;
        self.frames(lifetime + 1.0)?;
        self.listed(&format!("held by {what}"), &[0])?;
        let released_at = self.clock;
        release(self)?;
        let left = lifetime - RUNS_BEFORE_THE_HOLD;
        self.frames_until(released_at + left - TIMED_CHANGE_LAG)?;
        self.listed(&format!("{what} let go, with time left"), &[0])?;
        self.frames_until(released_at + left + TIMED_CHANGE_LAG)?;
        self.listed(&format!("{what} let go, time up"), &[])?;
        self.app_heard(&format!("{what} let go, time up"), &[TIMEOUT], 0)?;
        self.hears(&format!("held by {what}"), &[])
    }

    fn held_by_hover(&mut self) -> Step {
        let key = self.toast(0).key.clone();
        let away = self.p.away_key.clone();
        self.held(
            "the pointer",
            |c| c.hover("the pointer on the toast", &key),
            |c| c.hover("the pointer away", &away),
        )
    }

    /// A press gives the toast focus, which holds nothing on its own: only the pointer does,
    /// while it stays. A toast its buttons cover has no place for such a press.
    fn held_by_a_press(&mut self) -> Step {
        let step = "a press on the toast";
        self.show_alone(0)?;
        let beside = self.beside_the_buttons(step, 0)?;
        self.close_by_hand(0)?;
        if beside.is_none() {
            return Ok(());
        }
        let away = self.p.away_key.clone();
        self.held(
            "the pointer after a press",
            |c| match c.beside_the_buttons(step, 0)? {
                Some(at) => c.press_at(at),
                None => c.check(&format!("{step}: a place beside its buttons"), true, false),
            },
            |c| c.hover("the pointer away after the press", &away),
        )
    }

    fn held_by_focus(&mut self) -> Step {
        let t = self.toast(0).clone();
        let lifetime = t.lifetime.expect("toast 0 closes on its own");
        self.show_alone(0)?;
        self.key("F6 into the toasts", Key::Function(6))?;
        self.focused("F6 into the toasts", &t.key)?;
        self.frames(lifetime + 1.0)?;
        self.listed("held by focus", &[0])?;
        self.key("Escape closes it", Key::Escape)?;
        self.listed("Escape closes it", &[])?;
        self.app_heard("Escape closes it", &[ESCAPE], 0)?;
        self.focused("Escape closes it", &t.trigger_key)?;
        self.hears("held by focus", &[])
    }

    fn held_by_the_window(&mut self, hidden: bool) -> Step {
        let what = if hidden {
            "a hidden window"
        } else {
            "an inactive window"
        };
        let set = move |c: &mut Self, on: bool| -> Step {
            match hidden {
                true => c.rt.set_live_visible(!on),
                false => c.rt.window_focus(!on),
            }
            c.frames(FRAME * 2.0)
        };
        self.held(what, |c| set(c, true), |c| set(c, false))
    }

    /// Toast 0 is the one focus was in last, which Rune's F6 comes back to while it shows.
    fn focus_after_close(&mut self) -> Step {
        let (first, second) = (self.toast(0).clone(), self.toast(1).clone());
        self.show_alone(1)?;
        self.press("show toast 0 in front", &first.trigger_key)?;
        self.frames(READ_WAIT)?;
        let both = self.newest(&[0, 1]);
        self.listed("two shown", &both)?;
        self.hears("two shown", &[words(&first)])?;
        self.key("F6 to the newest", Key::Function(6))?;
        self.focused("F6 to the newest", &first.key)?;
        self.key("Escape on the newest", Key::Escape)?;
        self.listed("Escape on the newest", &[1])?;
        self.app_heard("Escape on the newest", &[ESCAPE], 0)?;
        if both.len() == 1 {
            self.focused("Escape on the only one shown", &first.trigger_key)?;
            self.close_by_hand(1)?;
            return self.hears("focus after close", &[]);
        }
        self.focused("Escape on the newest", &second.key)?;
        self.key("Escape on the last", Key::Escape)?;
        self.listed("Escape on the last", &[])?;
        self.app_heard("Escape on the last", &[ESCAPE], 0)?;
        self.focused("Escape on the last", &first.trigger_key)?;
        self.hears("focus after close", &[])
    }

    fn together(&mut self) -> Step {
        let (first, second) = (self.toast(0).clone(), self.toast(1).clone());
        let a = self.point("show two at once", &first.trigger_key)?;
        let b = self.point("show two at once", &second.trigger_key)?;
        for (x, y) in [a, b] {
            self.rt.pointer_move(x, y);
            self.rt.pointer_down(x, y);
            self.rt.pointer_up(x, y);
        }
        self.frames(READ_WAIT)?;
        let shown = self.newest(&[1, 0]);
        self.listed("two at once", &shown)?;
        let read: Vec<ExpectedToast> = shown.iter().map(|&at| self.toast(at).clone()).collect();
        let texts: Vec<String> = read.iter().map(|t| words(t).words).collect();
        let joined = Heard {
            words: sentences(&texts.iter().map(String::as_str).collect::<Vec<_>>()),
            assertive: read.iter().any(|t| t.assertive),
        };
        self.hears("two at once", &[joined])?;
        self.close_by_hand(1)?;
        self.close_by_hand(0)?;
        self.hears("two at once, closed", &[])
    }

    fn newest(&self, newest_first: &[usize]) -> Vec<usize> {
        newest_first
            .iter()
            .copied()
            .take(self.p.max_visible)
            .collect()
    }

    fn overflow(&mut self) -> Step {
        let count = self.p.toasts.len();
        let mut heard = Vec::new();
        for at in 0..count {
            let t = self.toast(at).clone();
            self.press(&format!("overflow: show {}", t.key), &t.trigger_key)?;
            self.frames(APART)?;
            heard.push(words(&t));
        }
        let max = self.p.max_visible;
        let newest: Vec<usize> = (0..count).rev().take(max).collect();
        self.listed("overflow: the newest show", &newest)?;
        self.hears("overflow: each read as it showed", &heard)?;
        self.close_by_hand(count - 1)?;
        let back: Vec<usize> = (0..count - 1).rev().take(max).collect();
        self.listed("overflow: the newest waiting one shows again", &back)?;
        self.frames(READ_WAIT)?;
        self.hears("overflow: a toast shown again is not read again", &[])?;
        while let Some(&at) = self.shown_now()?.first() {
            self.close_by_hand(at)?;
        }
        self.listed("overflow: all closed", &[])
    }

    fn frames(&mut self, seconds: f64) -> Step {
        let until = self.clock + seconds;
        self.frames_until(until)
    }

    fn frames_until(&mut self, until: f64) -> Step {
        while self.clock + FRAME / 2.0 < until {
            self.rt.frame(FRAME);
            self.clock += FRAME;
            self.observe()?;
        }
        Ok(())
    }

    fn press(&mut self, step: &str, key: &str) -> Step {
        let at = self.point(step, key)?;
        self.press_at(at)
    }

    fn press_at(&mut self, (x, y): (f32, f32)) -> Step {
        self.rt.pointer_move(x, y);
        self.frames(FRAME)?;
        self.rt.pointer_down(x, y);
        self.rt.pointer_up(x, y);
        self.frames(FRAME)
    }

    /// The middle of the largest part of the toast that no button reaches, between the lines
    /// the buttons' edges draw across it. `None` when the buttons cover it.
    fn beside_the_buttons(&mut self, step: &str, at: usize) -> Step<Option<(f32, f32)>> {
        let t = self.toast(at).clone();
        let [x, y, w, h] = self.rect(step, &t.key)?;
        let (mut xs, mut ys) = (vec![x, x + w], vec![y, y + h]);
        let mut buttons = Vec::new();
        for button in [&t.action, &t.close].into_iter().flatten() {
            let [bx, by, bw, bh] = self.rect(step, &button.key)?;
            xs.extend([bx, bx + bw].map(|edge| edge.clamp(x, x + w)));
            ys.extend([by, by + bh].map(|edge| edge.clamp(y, y + h)));
            buttons.push([bx, by, bw, bh]);
        }
        xs.sort_by(f32::total_cmp);
        ys.sort_by(f32::total_cmp);
        let clear = |(px, py): (f32, f32)| {
            let on = |[bx, by, bw, bh]: &[f32; 4]| {
                (*bx..=bx + bw).contains(&px) && (*by..=by + bh).contains(&py)
            };
            !buttons.iter().any(on)
        };
        let largest = (xs.windows(2))
            .flat_map(|x| ys.windows(2).map(move |y| (x, y)))
            .map(|(x, y)| {
                let middle = ((x[0] + x[1]) / 2.0, (y[0] + y[1]) / 2.0);
                (middle, (x[1] - x[0]) * (y[1] - y[0]))
            })
            .filter(|&(middle, area)| area > 1.0 && clear(middle))
            .max_by(|(_, a), (_, b)| a.total_cmp(b));
        Ok(largest.map(|(middle, _)| middle))
    }

    fn activate(&mut self, step: &str, key: &str, how: Press) -> Step {
        match how {
            Press::Pointer => self.press(step, key)?,
            Press::Space => {
                self.focus(key)?;
                self.key(step, Key::Text(" ".into()))?;
            }
            Press::Enter => {
                self.focus(key)?;
                self.key(step, Key::Enter)?;
            }
        }
        self.frames(FRAME)
    }

    fn hover(&mut self, step: &str, key: &str) -> Step {
        let (x, y) = self.point(step, key)?;
        self.rt.pointer_move(x, y);
        self.frames(FRAME)
    }

    fn key(&mut self, step: &str, key: Key) -> Step {
        self.step = step.to_owned();
        self.rt.key(KeyEvent { key, mods: PLAIN });
        self.frames(FRAME * 2.0)
    }

    fn focus(&mut self, key: &str) -> Step {
        self.step = format!("focus {key}");
        let key = key.to_owned();
        self.rt.update(move |_, tx| tx.focus(key, true));
        self.frames(FRAME * 2.0)
    }

    fn point(&mut self, step: &str, key: &str) -> Step<(f32, f32)> {
        let [x, y, w, h] = self.rect(step, key)?;
        Ok((x + w / 2.0, y + h / 2.0))
    }

    fn rect(&mut self, step: &str, key: &str) -> Step<[f32; 4]> {
        self.step = step.to_owned();
        let rects: Vec<[f32; 4]> = self
            .rt
            .elements()
            .into_iter()
            .filter(|e| e.key.as_deref() == Some(key) && !e.exiting)
            .map(|e| e.rect)
            .collect();
        self.check(&format!("{step}: one element keyed {key}"), 1, rects.len())?;
        Ok(rects[0])
    }

    fn focus_now(&self) -> Option<String> {
        let focused = self.rt.elements().into_iter().find(|e| e.focused);
        focused.and_then(|e| e.key)
    }

    fn focused(&mut self, step: &str, key: &str) -> Step {
        let focused: Vec<Option<String>> = (self.rt.elements().into_iter())
            .filter(|e| e.focused)
            .map(|e| e.key)
            .collect();
        self.check(
            &format!("{step}: focus"),
            vec![Some(key.to_owned())],
            focused,
        )
    }

    fn shown_now(&mut self) -> Step<Vec<usize>> {
        let tree = self.rt.accessibility_json();
        let mut shown = Vec::new();
        for item in all(&tree, |n| n["role"] == LIST_ITEM) {
            let key = item["key"].as_str().unwrap_or_default();
            let at = self.p.toasts.iter().position(|t| t.key == key);
            self.check(
                &format!("{}: {key} is a toast of the fixture", self.step),
                true,
                at.is_some(),
            )?;
            shown.extend(at);
        }
        Ok(shown)
    }

    fn listed(&mut self, step: &str, expected: &[usize]) -> Step {
        let keys = |at: &[usize]| -> Vec<String> {
            at.iter().map(|&i| self.p.toasts[i].key.clone()).collect()
        };
        let shown = self.shown_now()?;
        let (expected, shown) = (keys(expected), keys(&shown));
        self.check(
            &format!("{step}: the toasts shown, newest first"),
            expected,
            shown,
        )
    }

    /// The reasons the app heard for every close so far, and how many times its action ran.
    fn app_log(&mut self, step: &str) -> Step<(Vec<String>, u64)> {
        let tree = self.rt.accessibility_json();
        let p = self.p;
        let mut named = |key: &str| -> Step<String> {
            let found = all(&tree, |n| n["key"] == key);
            self.check(&format!("{step}: one element keyed {key}"), 1, found.len())?;
            let live = states(found[0])
                .iter()
                .any(|state| state.starts_with("live-"));
            self.check(&format!("{step}: {key} is not a live region"), false, live)?;
            Ok(found[0]["name"].as_str().unwrap_or_default().to_owned())
        };
        let closes = named(&p.dismissals_key)?;
        let actions = named(&p.actions_key)?;
        let count = actions.parse().ok();
        let key = &p.actions_key;
        self.check(
            &format!("{step}: {key} is named by a count"),
            true,
            count.is_some(),
        )?;
        let closes = closes.split_whitespace().map(str::to_owned).collect();
        Ok((closes, count.unwrap_or_default()))
    }

    /// The app heard `closes` since the last call, each by its reason, and ran its action `runs`
    /// times.
    fn app_heard(&mut self, step: &str, closes: &[&str], runs: u64) -> Step {
        let (heard, actions) = self.app_log(step)?;
        let new = heard.get(self.closes_seen..).unwrap_or_default().to_vec();
        let ran = actions.checked_sub(self.actions_seen);
        (self.closes_seen, self.actions_seen) = (heard.len(), actions);
        self.check(
            &format!("{step}: the reason the app heard for each close"),
            closes.to_vec(),
            new.iter().map(String::as_str).collect(),
        )?;
        self.check(&format!("{step}: actions run"), Some(runs), ran)
    }

    fn hears(&mut self, step: &str, expected: &[Heard]) -> Step {
        let heard = std::mem::take(&mut self.heard);
        self.check(&format!("{step}: what was read"), expected.to_vec(), heard)
    }

    fn observe(&mut self) -> Step {
        let tree = self.rt.accessibility_json();
        let announcer = all(&tree, |n| n["role"] == STATUS && n.get("key").is_none())
            .first()
            .map(|&n| Heard {
                words: n["name"].as_str().unwrap_or_default().to_owned(),
                assertive: states(n).contains(&"live-assertive"),
            });
        if let Some(said) = &announcer
            && announcer != self.announcer
            && !said.words.is_empty()
        {
            self.heard.push(Heard {
                words: said.words.trim_end_matches('\u{200B}').to_owned(),
                assertive: said.assertive,
            });
        }
        self.announcer = announcer;
        let shown = self.shown_now()?;
        let step = self.step.clone();
        self.check(
            &format!("{step}: at most {} shown", self.p.max_visible),
            true,
            shown.len() <= self.p.max_visible,
        )?;
        self.region(&step, &tree, !shown.is_empty())?;
        for at in shown {
            self.toast_reads(&step, &tree, at)?;
        }
        Ok(())
    }

    fn region(&mut self, step: &str, tree: &Value, holds: bool) -> Step {
        let key = self.p.region_key.as_str();
        let found = all(tree, |n| n["key"] == key);
        let region = found.first();
        let role = region.and_then(|r| r["role"].as_str()).unwrap_or_default();
        let name = region.and_then(|r| r["name"].as_str()).unwrap_or_default();
        let shortcut = region
            .and_then(|r| r["shortcut"].as_str())
            .unwrap_or_default();
        let expected = match holds {
            true => (REGION, self.p.region_name.as_str(), SHORTCUT),
            false => ("", "", ""),
        };
        let observed = (if role == REGION { REGION } else { "" }, name, shortcut);
        self.check(
            &format!("{step}: the region's role, name and shortcut"),
            expected,
            observed,
        )
    }

    fn toast_reads(&mut self, step: &str, tree: &Value, at: usize) -> Step {
        let t = self.toast(at).clone();
        let node = all(tree, |n| n["key"] == t.key.as_str())[0];
        let description = node["description"].as_str().filter(|d| !d.is_empty());
        self.check(
            &format!("{step}: {} reads", t.key),
            (t.title.as_str(), t.description.as_deref(), true),
            (
                node["name"].as_str().unwrap_or_default(),
                description,
                actions(node).contains(&"focus"),
            ),
        )?;
        for button in [&t.action, &t.close].into_iter().flatten() {
            let found = all(node, |n| n["key"] == button.key.as_str());
            let read = found.first().map(|b| {
                (
                    b["role"].as_str().unwrap_or_default().to_owned(),
                    b["name"].as_str().unwrap_or_default().to_owned(),
                    actions(b).contains(&"focus"),
                )
            });
            self.check(
                &format!("{step}: {} reads", button.key),
                Some((BUTTON.to_owned(), button.name.clone(), true)),
                read,
            )?;
        }
        Ok(())
    }

    fn check<T: PartialEq + std::fmt::Debug>(
        &mut self,
        step: &str,
        expected: T,
        observed: T,
    ) -> Step {
        self.report.assertions += 1;
        if expected == observed {
            return Ok(());
        }
        Err(PatternError::Assertion {
            step: step.to_owned(),
            expected: format!("{expected:?}"),
            observed: format!("{observed:?}"),
        })
    }
}

fn words(t: &ExpectedToast) -> Heard {
    let mut parts = vec![t.title.as_str()];
    parts.extend(t.description.as_deref());
    Heard {
        words: sentences(&parts),
        assertive: t.assertive,
    }
}

fn sentences(texts: &[&str]) -> String {
    let mut all = String::new();
    for text in texts.iter().map(|t| t.trim()).filter(|t| !t.is_empty()) {
        if !all.is_empty() {
            let stop = ['.', '!', '?', '…', '。', '！', '？'];
            all.push_str(if all.ends_with(stop) { " " } else { ". " });
        }
        all.push_str(text);
    }
    all
}
