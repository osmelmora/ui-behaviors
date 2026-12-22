use std::collections::HashSet;

use rune::rune_a11y::Action as Ak;
use rune::rune_json::Value;
use rune::{Key, KeyEvent, Mods, Runtime};

use super::overlay::{PLAIN, PatternRun, SHIFT};
use super::{FRAME, PatternError, PatternReport, actions, all, new_words, said, states};

const GROUP: &str = "group";

const ALT: Mods = Mods { alt: true, ..PLAIN };
const ALT_SHIFT: Mods = Mods {
    alt: true,
    shift: true,
    ..PLAIN
};

/// A board of movable items between two focusable sentinels, by vercel's `createMove`, its
/// `move`, `move group` and `move zoom` docs specs and its `move-key-step` test. The check
/// drives Alt with the arrows on each kind of item, a pointer drag and an assistive Click, and
/// reads what a reader hears after each, said assertively in vercel's English ("Lemon moved to
/// 148, 76.").
///
/// The fixture shows the positions the app holds in the tree, as the name of an element. Only
/// a move the app takes changes them. The app takes every move while its refusal is off
/// ([`refuse_key`](Self::refuse_key)).
#[derive(Clone, Debug)]
pub struct MovePattern {
    /// The board: a `group` named [`name`](Self::name), whose top left corner is where a
    /// position of 0, 0 places an item.
    pub board_key: String,
    /// The board's accessible name.
    pub name: String,
    /// A focusable control before the board, in tree order.
    pub before_key: String,
    /// The focusable control after the board, where Tab out of the last item lands.
    pub after_key: String,
    /// The items in the board's order: at least three, names unique, the first enabled and not
    /// in [`group`](Self::group), and at least one disabled.
    pub items: Vec<ExpectedMoveItem>,
    /// The grid a nudge and a drop land on, and how far Alt with an arrow nudges. Above 0.
    pub step: f64,
    /// How far Alt with Shift and an arrow nudges. Above 0.
    pub large_step: f64,
    /// The box every item's position stays in, as `[min x, min y, max x, max y]`. It leaves the
    /// first item and the group's first enabled item room to move toward its middle, so every
    /// drag the check makes moves them.
    pub bounds: [f64; 4],
    /// The names of the items the app's group gives for any of them, in the order it gives
    /// them: at least two enabled, and the first item not among them. A name listed twice moves
    /// its item once, and counts once in what a reader hears. Every other item moves alone.
    pub group: Vec<String>,
    /// Named by the positions the app holds, in the board's order, joined by `"; "`: each
    /// item's name, a space, then its x and y as Rust prints an `f64`, joined by `", "`, as in
    /// `"Lemon 108, 96"`.
    pub positions_key: String,
    /// A control, outside the Tab order between [`before_key`](Self::before_key) and
    /// [`after_key`](Self::after_key), whose assistive Click turns on the app's refusal of every
    /// move, and a second Click turns it off.
    pub refuse_key: String,
    /// A control, outside that Tab order, whose assistive Click draws the board
    /// [`zoom`](Self::zoom) times its size from its top left corner at once and passes that as
    /// the move's scale, and a second Click draws it at its size again.
    pub zoom_key: String,
    /// The scale [`zoom_key`](Self::zoom_key) sets. Above 0 and not 1.
    pub zoom: f64,
}

/// One item as the user should meet it.
#[derive(Clone, Debug)]
pub struct ExpectedMoveItem {
    /// The item, a `group` inside the board named [`name`](Self::name), and a Tab stop.
    pub key: String,
    /// The item's accessible name.
    pub name: String,
    /// Where the app holds it at the start, inside the bounds.
    pub position: (f64, f64),
    /// Its width and height at the board's own size.
    pub size: (f64, f64),
    /// `false` for an item that reads as disabled and that no key, drag or group moves.
    pub enabled: bool,
}

pub(super) fn check<S: 'static>(
    rt: &mut Runtime<S>,
    p: &MovePattern,
) -> Result<PatternReport, PatternError> {
    let mut c = MoveCheck::new(rt, p)?;
    c.expect("start", None)?;
    c.tab_order()?;
    c.arrows()?;
    c.up_to_the_bounds()?;
    c.disabled()?;
    c.group_nudge()?;
    c.assistive_click()?;
    c.drag()?;
    c.under_threshold()?;
    c.drag_cancelled()?;
    c.group_drag()?;
    c.zoomed_drag()?;
    c.refused()?;
    c.run.report.result()
}

pub(super) fn js_round(v: f64) -> f64 {
    let r = v.round();
    match v - r == 0.5 {
        true => r + 1.0,
        false => r,
    }
}

fn heard(name: &str, count: usize, (x, y): (f64, f64)) -> Option<String> {
    let name = match count {
        1 => name.to_owned(),
        n => format!("{n} items"),
    };
    Some(format!(
        "{name} moved to {}, {}.",
        js_number(x),
        js_number(y)
    ))
}

/// `v` as vercel's message prints it, as JavaScript's `String(v)` writes it: the fewest digits
/// that read back as `v`, the nearer of two and the even one of two as near, with an exponent
/// below 1e-6 and from 1e21 up, and -0 as "0".
pub(super) fn js_number(v: f64) -> String {
    if v == 0.0 {
        return "0".to_owned();
    }
    let sign = if v < 0.0 { "-" } else { "" };
    if !v.is_finite() {
        return match v.is_nan() {
            true => "NaN".to_owned(),
            false => format!("{sign}Infinity"),
        };
    }
    let size = v.abs();
    let Some((digits, exponent)) = (0..17).find_map(|after| reading_back(size, after)) else {
        return v.to_string();
    };
    let point = exponent + 1;
    let body = if !(-6..21).contains(&exponent) {
        let (first, rest) = digits.split_at(1);
        let dot = if rest.is_empty() { "" } else { "." };
        let towards = if exponent < 0 { "-" } else { "+" };
        format!("{first}{dot}{rest}e{towards}{}", exponent.abs())
    } else if point <= 0 {
        format!("0.{}{digits}", "0".repeat(-point as usize))
    } else if digits.len() as i32 <= point {
        format!(
            "{digits}{}",
            "0".repeat((point - digits.len() as i32) as usize)
        )
    } else {
        let (whole, fraction) = digits.split_at(point as usize);
        format!("{whole}.{fraction}")
    };
    format!("{sign}{body}")
}

/// The digits, `after + 1` of them, that read back as `size`, and the power of ten of the first:
/// Rust's nearest, rounded half to even, else its neighbour across `size`.
fn reading_back(size: f64, after: usize) -> Option<(String, i32)> {
    let nearest = format!("{size:.after$e}");
    let (mantissa, exponent) = nearest.split_once('e')?;
    let scale = exponent.parse::<i32>().ok()? - after as i32;
    let n: u64 = mantissa.replace('.', "").parse().ok()?;
    let found = [n, n - 1, n + 1]
        .into_iter()
        .find(|n| format!("{n}e{scale}").parse::<f64>() == Ok(size))?;
    let digits = found.to_string();
    let exponent = scale + digits.len() as i32 - 1;
    Some((digits.trim_end_matches('0').to_owned(), exponent))
}

pub(super) fn said_assertively(tree: &Value) -> bool {
    all(tree, |n| n["role"] == "status" && n.get("key").is_none())
        .first()
        .is_some_and(|n| states(n).contains(&"live-assertive"))
}

fn arrow(key: &Key) -> (f64, f64) {
    match key {
        Key::Up => (0.0, -1.0),
        Key::Down => (0.0, 1.0),
        Key::Left => (-1.0, 0.0),
        Key::Right => (1.0, 0.0),
        _ => (0.0, 0.0),
    }
}

struct Focus {
    key: String,
    ring: bool,
}

struct Shown {
    items: Vec<usize>,
    travel: (f32, f32),
}

struct MoveCheck<'a, 'p, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'p MovePattern,
    positions: Vec<(f64, f64)>,
    scale: f64,
    refusing: bool,
    shown: Option<Shown>,
    focus: Option<Focus>,
    heard: String,
}

impl<'a, 'p, S: 'static> MoveCheck<'a, 'p, S> {
    fn new(rt: &'a mut Runtime<S>, p: &'p MovePattern) -> Result<Self, PatternError> {
        let mut run = PatternRun::new(rt);
        let mut names: Vec<_> = p.items.iter().map(|i| &i.name).collect();
        names.sort();
        names.dedup();
        run.check("fixture: unique item names", p.items.len(), names.len())?;
        let in_group = |name: &str| p.group.iter().any(|g| g == name);
        let enabled_in_group = (p.items.iter())
            .filter(|i| i.enabled && in_group(&i.name))
            .count();
        let fits = p.items.len() >= 3
            && p.items[0].enabled
            && !in_group(&p.items[0].name)
            && p.items.iter().any(|i| !i.enabled)
            && enabled_in_group >= 2
            && p.group.iter().all(|g| p.items.iter().any(|i| i.name == *g));
        run.check(
            "fixture: three items or more, the first enabled and alone, one disabled, and a \
             group of two enabled items or more",
            true,
            fits,
        )?;
        let positive = [p.step, p.large_step, p.zoom].iter().all(|v| *v > 0.0);
        run.check(
            "fixture: a step, a large step and a zoom above 0, the zoom not 1",
            true,
            positive && p.zoom != 1.0,
        )?;
        let tree = run.settle("start")?;
        let heard = said(&tree);
        Ok(MoveCheck {
            run,
            p,
            positions: p.items.iter().map(|i| i.position).collect(),
            scale: 1.0,
            refusing: false,
            shown: None,
            focus: None,
            heard,
        })
    }

    fn n(&self) -> usize {
        self.p.items.len()
    }

    fn index_of(&self, name: &str) -> Option<usize> {
        self.p.items.iter().position(|i| i.name == name)
    }

    fn moving_with(&self, on: usize) -> Vec<usize> {
        let item = &self.p.items[on];
        if !item.enabled {
            return Vec::new();
        }
        if !self.p.group.contains(&item.name) {
            return vec![on];
        }
        let mut members = Vec::new();
        for i in self.p.group.iter().filter_map(|g| self.index_of(g)) {
            if self.p.items[i].enabled && !members.contains(&i) {
                members.push(i);
            }
        }
        members
    }

    fn group_members(&self) -> Vec<usize> {
        let first = (self.p.group.iter())
            .filter_map(|g| self.index_of(g))
            .find(|&i| self.p.items[i].enabled);
        first.map(|i| self.moving_with(i)).unwrap_or_default()
    }

    fn land(&self, (x, y): (f64, f64)) -> (f64, f64) {
        let step = self.p.step;
        let [min_x, min_y, max_x, max_y] = self.p.bounds;
        let x = js_round(x / step) * step;
        let y = js_round(y / step) * step;
        (x.max(min_x).min(max_x), y.max(min_y).min(max_y))
    }

    fn moved(&mut self, items: &[usize], by: (f64, f64)) -> Option<String> {
        let to: Vec<(usize, (f64, f64))> = (items.iter())
            .map(|&i| {
                let (x, y) = self.positions[i];
                (i, self.land((x + by.0, y + by.1)))
            })
            .collect();
        let changed = to.iter().any(|&(i, at)| at != self.positions[i]);
        if !changed || self.refusing {
            return None;
        }
        for &(i, at) in &to {
            self.positions[i] = at;
        }
        let (first, at) = to[0];
        heard(&self.p.items[first].name, to.len(), at)
    }

    fn focus_on(&mut self, key: &str, ring: bool) {
        self.focus = Some(Focus {
            key: key.to_owned(),
            ring,
        });
    }

    fn expect(&mut self, step: &str, heard: Option<String>) -> Result<(), PatternError> {
        let tree = self.run.settle(step)?;
        self.board(step, &tree)?;
        self.places(step)?;
        self.held(step, &tree)?;
        let now = said(&tree);
        let words = new_words(now.clone(), &self.heard);
        let read = words.map(|words| (words, said_assertively(&tree)));
        self.run.check(
            &format!("{step}: what a reader hears, and whether assertively"),
            heard.map(|words| (words, true)),
            read,
        )?;
        self.heard = now;
        match &self.focus {
            Some(focus) => self.run.focused(step, &focus.key, focus.ring),
            None => self.run.nothing_focused(step),
        }
    }

    fn board(&mut self, step: &str, tree: &Value) -> Result<(), PatternError> {
        let board = self.run.keyed(step, tree, &self.p.board_key)?;
        let role = board["role"].as_str().unwrap_or_default();
        self.run
            .check(&format!("{step}: the board's role"), GROUP, role)?;
        let name = board["name"].as_str().unwrap_or_default();
        self.run.check(
            &format!("{step}: the board's name"),
            self.p.name.as_str(),
            name,
        )?;
        let keys: HashSet<&str> = self.p.items.iter().map(|i| i.key.as_str()).collect();
        let read: Vec<(&str, &str, &str, bool, bool)> = all(board, |n| {
            n["key"].as_str().is_some_and(|k| keys.contains(k))
        })
        .into_iter()
        .map(|item| {
            (
                item["key"].as_str().unwrap_or_default(),
                item["role"].as_str().unwrap_or_default(),
                item["name"].as_str().unwrap_or_default(),
                states(item).contains(&"disabled"),
                actions(item).contains(&"click"),
            )
        })
        .collect();
        let expected: Vec<(&str, &str, &str, bool, bool)> = (self.p.items.iter())
            .map(|i| (i.key.as_str(), GROUP, i.name.as_str(), !i.enabled, false))
            .collect();
        self.run.check(
            &format!("{step}: each item in the board, its role, name, disabled state and no click"),
            expected,
            read,
        )
    }

    fn rect(&mut self, step: &str, key: &str) -> Result<[f32; 4], PatternError> {
        let rects: Vec<[f32; 4]> = (self.run.rt.elements().into_iter())
            .filter(|e| e.key.as_deref() == Some(key) && !e.exiting)
            .map(|e| e.rect)
            .collect();
        self.run
            .check(&format!("{step}: one element keyed {key}"), 1, rects.len())?;
        Ok(rects[0])
    }

    fn places(&mut self, step: &str) -> Result<(), PatternError> {
        let board_key = self.p.board_key.clone();
        let [ox, oy, _, _] = self.rect(step, &board_key)?;
        let half = |v: f32| (v * 2.0).round() / 2.0;
        for i in 0..self.n() {
            let item = &self.p.items[i];
            let (key, name, size) = (item.key.clone(), item.name.clone(), item.size);
            let travel = match &self.shown {
                Some(shown) if shown.items.contains(&i) => shown.travel,
                _ => (0.0, 0.0),
            };
            let (x, y) = self.positions[i];
            let s = self.scale;
            let expected = [
                ox + (x * s) as f32 + travel.0,
                oy + (y * s) as f32 + travel.1,
                (size.0 * s) as f32,
                (size.1 * s) as f32,
            ];
            let drawn = self.rect(step, &key)?;
            self.run.check(
                &format!("{step}: {name} drawn where the app holds it, moved by a drag"),
                expected.map(half),
                drawn.map(half),
            )?;
        }
        Ok(())
    }

    fn held(&mut self, step: &str, tree: &Value) -> Result<(), PatternError> {
        let node = self.run.keyed(step, tree, &self.p.positions_key)?;
        let read = node["name"].as_str().unwrap_or_default().to_owned();
        let expected: Vec<String> = (self.p.items.iter().zip(&self.positions))
            .map(|(item, (x, y))| format!("{} {x}, {y}", item.name))
            .collect();
        self.run.check(
            &format!("{step}: the positions the app holds"),
            expected.join("; "),
            read,
        )
    }

    fn key_with(
        &mut self,
        step: &str,
        key: Key,
        mods: Mods,
        heard: Option<String>,
    ) -> Result<(), PatternError> {
        self.run.key(step, key, mods)?;
        self.expect(step, heard)
    }

    fn nudge(&mut self, step: &str, on: usize, key: Key, mods: Mods) -> Result<(), PatternError> {
        let by = match mods.shift {
            true => self.p.large_step,
            false => self.p.step,
        };
        let (dx, dy) = arrow(&key);
        let items = self.moving_with(on);
        let heard = self.moved(&items, (dx * by, dy * by));
        self.key_with(step, key, mods, heard)
    }

    fn focus_item(&mut self, step: &str, at: usize) -> Result<(), PatternError> {
        let key = self.p.items[at].key.clone();
        self.run.focus(step, &key)?;
        self.focus_on(&key, true);
        self.expect(step, None)
    }

    fn ax_click(
        &mut self,
        step: &str,
        key: &str,
        took: bool,
        heard: Option<String>,
    ) -> Result<(), PatternError> {
        let done = self.run.rt.accessibility_action(key, Ak::Click, None);
        self.run
            .check(&format!("{step}: whether {key} takes it"), took, done)?;
        self.run.rt.frame(FRAME);
        self.expect(step, heard)
    }

    fn tab_order(&mut self) -> Result<(), PatternError> {
        let before = self.p.before_key.clone();
        self.run
            .focus("focus the control before the board", &before)?;
        self.focus_on(&before, true);
        self.expect("focus the control before the board", None)?;
        for at in 0..self.n() {
            let step = format!("Tab onto {}", self.p.items[at].name);
            self.focus_on(&self.p.items[at].key.clone(), true);
            self.key_with(&step, Key::Tab, PLAIN, None)?;
        }
        let after = self.p.after_key.clone();
        self.focus_on(&after, true);
        self.key_with("Tab past the last item", Key::Tab, PLAIN, None)?;
        for at in (0..self.n()).rev() {
            let step = format!("Shift-Tab back onto {}", self.p.items[at].name);
            self.focus_on(&self.p.items[at].key.clone(), true);
            self.key_with(&step, Key::Tab, SHIFT, None)?;
        }
        Ok(())
    }

    fn arrows(&mut self) -> Result<(), PatternError> {
        self.focus_item("focus the first item", 0)?;
        for key in [Key::Right, Key::Down, Key::Left, Key::Up] {
            let step = format!("Alt with {key:?} nudges it a step");
            self.nudge(&step, 0, key, ALT)?;
        }
        self.nudge(
            "Alt with Shift and Down nudges it the large step",
            0,
            Key::Down,
            ALT_SHIFT,
        )?;
        self.nudge(
            "Alt with Shift and Up nudges it back",
            0,
            Key::Up,
            ALT_SHIFT,
        )?;
        self.key_with("Down without Alt moves nothing", Key::Down, PLAIN, None)?;
        self.key_with("Alt with Home moves nothing", Key::Home, ALT, None)
    }

    fn up_to_the_bounds(&mut self) -> Result<(), PatternError> {
        let [min_x, _, max_x, _] = self.p.bounds;
        let presses = ((max_x - min_x) / self.p.large_step).ceil() as usize + 1;
        for _ in 0..presses {
            if self.positions[0].0 >= max_x {
                break;
            }
            self.nudge(
                "Alt with Shift and Right nudges it toward its bound",
                0,
                Key::Right,
                ALT_SHIFT,
            )?;
        }
        self.run.check(
            "Alt with Shift and Right reaches the bound",
            max_x,
            self.positions[0].0,
        )?;
        self.nudge(
            "Alt with Right at the bound moves nothing",
            0,
            Key::Right,
            ALT,
        )
    }

    fn disabled(&mut self) -> Result<(), PatternError> {
        let found = (0..self.n()).find(|&i| !self.p.items[i].enabled);
        self.run.check("a disabled item", true, found.is_some())?;
        let at = found.unwrap_or_default();
        self.focus_item("focus the disabled item", at)?;
        self.nudge("Alt with Down on it moves nothing", at, Key::Down, ALT)?;
        let grip = self.grip("press the disabled item", at)?;
        self.press("press the disabled item", grip, at)?;
        let to = (grip.0 + 30.0, grip.1 + 20.0);
        self.pointer_to(to);
        self.expect("a drag of the disabled item draws it where it was", None)?;
        self.release(to);
        self.expect("its release moves nothing", None)
    }

    fn group_nudge(&mut self) -> Result<(), PatternError> {
        let members = self.group_members();
        let first = members[0];
        self.focus_item("focus the group's first enabled item", first)?;
        let key = self.toward_middle_y(first);
        self.nudge("Alt with an arrow nudges the whole group", first, key, ALT)
    }

    fn assistive_click(&mut self) -> Result<(), PatternError> {
        for at in 0..self.n() {
            let item = &self.p.items[at];
            let step = format!("an assistive Click on {} does nothing", item.name);
            let key = item.key.clone();
            self.ax_click(&step, &key, false, None)?;
        }
        Ok(())
    }

    fn grip(&mut self, step: &str, at: usize) -> Result<(f32, f32), PatternError> {
        let key = self.p.items[at].key.clone();
        let [x, y, w, h] = self.rect(step, &key)?;
        let mut over = Vec::new();
        for later in at + 1..self.n() {
            let key = self.p.items[later].key.clone();
            over.push(self.rect(step, &key)?);
        }
        let free = |(px, py): (f32, f32)| {
            (over.iter())
                .all(|&[ox, oy, ow, oh]| px < ox || px > ox + ow || py < oy || py > oy + oh)
        };
        let grid = (0..5).flat_map(|i| (0..5).map(move |j| (i, j)));
        let points = grid.map(|(i, j)| {
            let t = |k: i32, size: f32| 1.0 + (size - 2.0) * k as f32 / 4.0;
            (x + t(i, w), y + t(j, h))
        });
        let found = std::iter::once((x + w / 2.0, y + h / 2.0))
            .chain(points)
            .find(|&p| free(p));
        self.run.check(
            &format!("fixture: {step}: a point on the item that no later item covers"),
            true,
            found.is_some(),
        )?;
        Ok(found.unwrap_or_default())
    }

    fn press(&mut self, step: &str, at: (f32, f32), item: usize) -> Result<(), PatternError> {
        self.run.rt.pointer_move(at.0, at.1);
        self.run.rt.pointer_down(at.0, at.1);
        self.run.rt.frame(FRAME);
        let key = self.p.items[item].key.clone();
        self.focus_on(&key, false);
        self.expect(step, None)
    }

    fn pointer_to(&mut self, at: (f32, f32)) {
        self.run.rt.pointer_move(at.0, at.1);
        self.run.rt.frame(FRAME);
    }

    fn release(&mut self, at: (f32, f32)) {
        self.run.rt.pointer_up(at.0, at.1);
        self.run.rt.frame(FRAME);
    }

    fn toward_middle_y(&self, at: usize) -> Key {
        let [_, min_y, _, max_y] = self.p.bounds;
        match self.positions[at].1 <= (min_y + max_y) / 2.0 {
            true => Key::Down,
            false => Key::Up,
        }
    }

    fn travel(&self, at: usize) -> (f32, f32) {
        let [min_x, min_y, max_x, max_y] = self.p.bounds;
        let (x, y) = self.positions[at];
        let sign = |v: f64, mid: f64| if v <= mid { 1.0 } else { -1.0 };
        (
            30.0 * sign(x, (min_x + max_x) / 2.0),
            20.0 * sign(y, (min_y + max_y) / 2.0),
        )
    }

    fn drag_by(
        &mut self,
        name: &str,
        at: usize,
        travel: (f32, f32),
    ) -> Result<(f32, f32), PatternError> {
        let grip = self.grip(&format!("press {name}"), at)?;
        self.press(&format!("press {name}"), grip, at)?;
        let items = self.moving_with(at);
        for t in [0.5, 1.0] {
            let moved = (travel.0 * t, travel.1 * t);
            self.pointer_to((grip.0 + moved.0, grip.1 + moved.1));
            self.shown = Some(Shown {
                items: items.clone(),
                travel: moved,
            });
            let step = format!("drag {name} by {} and {} points", moved.0, moved.1);
            self.expect(&step, None)?;
        }
        Ok((grip.0 + travel.0, grip.1 + travel.1))
    }

    fn drop_at(
        &mut self,
        step: &str,
        at: usize,
        travel: (f32, f32),
        to: (f32, f32),
    ) -> Result<(), PatternError> {
        let items = self.moving_with(at);
        let by = (
            f64::from(travel.0) / self.scale,
            f64::from(travel.1) / self.scale,
        );
        let before: Vec<(f64, f64)> = items.iter().map(|&i| self.positions[i]).collect();
        let heard = self.moved(&items, by);
        let after: Vec<(f64, f64)> = items.iter().map(|&i| self.positions[i]).collect();
        if !self.refusing {
            self.run.check(
                &format!("fixture: {step} moves its items"),
                true,
                before != after,
            )?;
        }
        self.shown = None;
        self.release(to);
        self.expect(step, heard)
    }

    fn drag(&mut self) -> Result<(), PatternError> {
        let name = self.p.items[0].name.clone();
        let grip = self.grip("press the first item", 0)?;
        self.press("press the first item", grip, 0)?;
        self.pointer_to((grip.0 + 2.0, grip.1));
        self.expect("a 2-point move drags nothing", None)?;
        self.release((grip.0 + 2.0, grip.1));
        self.expect("its release moves nothing", None)?;
        let travel = self.travel(0);
        let to = self.drag_by(&name, 0, travel)?;
        self.drop_at("release the first item", 0, travel, to)
    }

    fn under_threshold(&mut self) -> Result<(), PatternError> {
        let grip = self.grip("click the first item", 0)?;
        self.press("press the first item without moving", grip, 0)?;
        self.release(grip);
        self.expect("release it where it went down", None)?;
        self.press("press it again", grip, 0)?;
        let nudge = (grip.0, grip.1 + 2.0);
        self.pointer_to(nudge);
        self.expect("move it 2 points", None)?;
        self.release(nudge);
        self.expect("release it 2 points from where it went down", None)
    }

    fn drag_cancelled(&mut self) -> Result<(), PatternError> {
        let name = self.p.items[0].name.clone();
        for cancel in ["Escape", "a window blur"] {
            let travel = self.travel(0);
            let to = self.drag_by(&name, 0, travel)?;
            self.shown = None;
            let step = format!("{cancel} puts it back");
            match cancel {
                "Escape" => {
                    let escape = KeyEvent {
                        key: Key::Escape,
                        mods: PLAIN,
                    };
                    self.run.rt.key(escape);
                    self.run.rt.frame(FRAME);
                }
                _ => {
                    self.run.blur_window(&step)?;
                    self.run.rt.window_focus(true);
                    self.run.rt.frame(FRAME);
                }
            }
            self.expect(&step, None)?;
            self.release(to);
            self.expect(&format!("the release after {cancel}"), None)?;
        }
        Ok(())
    }

    fn group_drag(&mut self) -> Result<(), PatternError> {
        let members = self.group_members();
        let at = members[members.len() - 1];
        let name = self.p.items[at].name.clone();
        let travel = self.travel(members[0]);
        let to = self.drag_by(&name, at, travel)?;
        self.drop_at("release the group", at, travel, to)
    }

    fn zoomed_drag(&mut self) -> Result<(), PatternError> {
        let zoom = self.p.zoom_key.clone();
        self.scale = self.p.zoom;
        self.ax_click("zoom the board", &zoom, true, None)?;
        let name = self.p.items[0].name.clone();
        let travel = self.travel(0);
        let to = self.drag_by(&name, 0, travel)?;
        self.drop_at("release the first item on the zoomed board", 0, travel, to)?;
        self.scale = 1.0;
        self.ax_click("zoom the board back", &zoom, true, None)
    }

    fn refused(&mut self) -> Result<(), PatternError> {
        let refuse = self.p.refuse_key.clone();
        self.refusing = true;
        self.ax_click("turn the app's refusal on", &refuse, true, None)?;
        self.focus_item("focus the first item to refuse its nudge", 0)?;
        let key = self.toward_middle_y(0);
        self.nudge("the app refuses a nudge, which stays put", 0, key, ALT)?;
        let name = self.p.items[0].name.clone();
        let travel = self.travel(0);
        let to = self.drag_by(&name, 0, travel)?;
        self.drop_at("the app refuses a drop, which goes back", 0, travel, to)?;
        self.refusing = false;
        self.ax_click("turn the app's refusal off", &refuse, true, None)
    }
}
