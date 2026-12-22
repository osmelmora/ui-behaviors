use rune::rune_a11y::Action as Ak;
use rune::rune_json::Value;
use rune::{Key, KeyEvent, PhysicalInput, Runtime};

use super::moving::js_number;
use super::overlay::{PLAIN, PatternRun, SHIFT};
use super::{FRAME, PatternError, PatternReport, all, new_words, said, states};

const GROUP: &str = "group";
const CHECKBOX: &str = "check-box";

const INSET: f64 = 2.0;
const NUDGE: f64 = 2.0;
const THRESHOLD: f32 = 3.0;

type StepResult = Result<(), PatternError>;

/// A surface whose items a drawn rectangle selects, by vercel's `createLasso`, its `touches`, its
/// lasso docs spec and its shapes and photos examples. The check drives drags around items, a
/// drag that only meets an item's edge, a press that moves under 3 points, drags that start on
/// an item, Shift at the press, an item the app won't let a rectangle select, Escape and a window
/// blur mid-drag, a selection the app refuses, the app swapping two items between a press and
/// its release, and a press, a move and a release in one frame. It also drives the keyboard's and
/// a reader's way to the same selection, which the app gives.
///
/// The fixture shows the selection the app holds in the tree, as the name of an element. Each
/// item reads the app's selection as a checked `checkbox`. The app takes every selection while
/// its refusal is off ([`refuse_key`](Self::refuse_key)), and nothing is selected at the start.
#[derive(Clone, Debug)]
pub struct LassoPattern {
    /// The surface: a `group` named [`name`](Self::name), drawn at its own size, that no other
    /// element covers. Points 2 in from its top left and bottom right corners are on no item.
    pub surface_key: String,
    /// The surface's accessible name.
    pub name: String,
    /// A focusable control before the surface, in tree order, after which Tab reaches the
    /// selectable items in the surface's order.
    pub before_key: String,
    /// The items in the surface's order, names unique and none overlapping another: at least
    /// three, the first two selectable, and one or more that aren't. The first lies right of and
    /// below the top left corner's press, with nothing else above or left of it.
    pub items: Vec<ExpectedLassoItem>,
    /// The rectangle: an element keyed so while a drag draws it, and absent otherwise. It is
    /// never in the accessibility tree.
    pub rectangle_key: String,
    /// The description an item carries while the rectangle touches it, and only then.
    pub touched_description: String,
    /// Named by the selection the app holds: the item names in the order it holds them, joined
    /// by `", "`, empty when it holds none. A rectangle the app takes sets the selection to its
    /// items in the order the rectangle gives them.
    pub selection_key: String,
    /// A control, outside the Tab order between [`before_key`](Self::before_key) and the items,
    /// whose assistive Click turns on the app's refusal of every selection a rectangle gives,
    /// and a second Click turns it off.
    pub refuse_key: String,
    /// A control, outside the Tab order between [`before_key`](Self::before_key) and the items,
    /// whose assistive Click swaps the rects of the first and the last item at once, and a
    /// second Click swaps them back. A rectangle keeps the rects its press read, as vercel's
    /// does. The swap changes which items a rectangle from the top left corner's press to the
    /// second item's middle touches.
    pub swap_key: String,
}

/// One item as the user should meet it.
#[derive(Clone, Debug)]
pub struct ExpectedLassoItem {
    /// The item, a `checkbox` inside the surface named [`name`](LassoPattern::name), checked
    /// while the app holds it selected. A selectable item is a Tab stop, and Space, a pointer's
    /// click and a reader's Click on it toggle it: out of the selection, or onto its end. One
    /// that isn't selectable reads as disabled, takes no focus and has no press of its own.
    pub key: String,
    /// The item's accessible name.
    pub name: String,
    /// Where the item is drawn in the surface, as `[x, y, width, height]` in the surface's
    /// points, its width and height above 0.
    pub rect: [f64; 4],
    /// `false` for an item that the app's `selectable` refuses, which no rectangle selects.
    pub selectable: bool,
}

pub(super) fn check<S: 'static>(
    rt: &mut Runtime<S>,
    p: &LassoPattern,
) -> Result<PatternReport, PatternError> {
    let mut c = LassoCheck::new(rt, p)?;
    c.keyboard()?;
    c.around()?;
    c.swapped_mid_drag()?;
    c.under_threshold()?;
    c.started_on_an_item()?;
    c.cancelled()?;
    c.shift_adds()?;
    c.not_selectable()?;
    c.refused()?;
    c.one_frame()?;
    c.edges()?;
    c.run.report.result()
}

fn words(count: usize) -> String {
    let noun = if count == 1 { "item" } else { "items" };
    format!("{} {noun} selected.", js_number(count as f64))
}

fn said_politely(tree: &Value) -> bool {
    all(tree, |n| n["role"] == "status" && n.get("key").is_none())
        .first()
        .is_some_and(|n| states(n).contains(&"live-polite"))
}

fn half(v: f32) -> f32 {
    (v * 2.0).round() / 2.0
}

#[derive(Clone)]
struct Press {
    from: (f32, f32),
    to: (f32, f32),
    on_surface: bool,
    base: Vec<usize>,
    swapped: bool,
}

struct Focus {
    key: String,
    ring: bool,
}

struct LassoCheck<'a, 'p, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'p LassoPattern,
    selection: Vec<usize>,
    press: Option<Press>,
    refusing: bool,
    swapped: bool,
    focus: Option<Focus>,
    heard: String,
}

impl<'a, 'p, S: 'static> LassoCheck<'a, 'p, S> {
    fn new(rt: &'a mut Runtime<S>, p: &'p LassoPattern) -> Result<Self, PatternError> {
        let mut run = PatternRun::new(rt);
        let mut names: Vec<_> = p.items.iter().map(|i| &i.name).collect();
        names.sort();
        names.dedup();
        run.check("fixture: unique item names", p.items.len(), names.len())?;
        let fits = p.items.len() >= 3
            && p.items[0].selectable
            && p.items[1].selectable
            && p.items.iter().any(|i| !i.selectable)
            && (p.items.iter()).all(|i| i.rect[2] > 0.0 && i.rect[3] > 0.0);
        run.check(
            "fixture: three items or more with a size, the first two selectable and one not",
            true,
            fits,
        )?;
        let tree = run.settle("start")?;
        let heard = said(&tree);
        Ok(LassoCheck {
            run,
            p,
            selection: Vec::new(),
            press: None,
            refusing: false,
            swapped: false,
            focus: None,
            heard,
        })
    }

    fn n(&self) -> usize {
        self.p.items.len()
    }

    fn element(&mut self, step: &str, key: &str) -> Result<Option<[f32; 4]>, PatternError> {
        let rects: Vec<[f32; 4]> = (self.run.rt.elements().into_iter())
            .filter(|e| e.key.as_deref() == Some(key) && !e.exiting)
            .map(|e| e.rect)
            .collect();
        self.run.check(
            &format!("{step}: at most one element keyed {key}"),
            true,
            rects.len() <= 1,
        )?;
        Ok(rects.first().copied())
    }

    fn surface(&mut self, step: &str) -> Result<[f32; 4], PatternError> {
        let key = self.p.surface_key.clone();
        let found = self.element(step, &key)?;
        self.run.check(
            &format!("{step}: the surface is drawn"),
            true,
            found.is_some(),
        )?;
        Ok(found.unwrap_or_default())
    }

    fn in_window(&mut self, step: &str, (x, y): (f64, f64)) -> Result<(f32, f32), PatternError> {
        let [ox, oy, _, _] = self.surface(step)?;
        Ok((ox + x as f32, oy + y as f32))
    }

    fn top_left(&mut self, step: &str) -> Result<(f32, f32), PatternError> {
        self.in_window(step, (INSET, INSET))
    }

    fn bottom_right(&mut self, step: &str) -> Result<(f32, f32), PatternError> {
        let [_, _, w, h] = self.surface(step)?;
        self.in_window(step, (f64::from(w) - INSET, f64::from(h) - INSET))
    }

    fn rect(&self, at: usize, swapped: bool) -> [f64; 4] {
        let last = self.n() - 1;
        match at {
            0 if swapped => self.p.items[last].rect,
            i if swapped && i == last => self.p.items[0].rect,
            i => self.p.items[i].rect,
        }
    }

    fn middle(&mut self, step: &str, at: usize) -> Result<(f32, f32), PatternError> {
        let [x, y, w, h] = self.rect(at, self.swapped);
        self.in_window(step, (x + w / 2.0, y + h / 2.0))
    }

    fn draft(&mut self, step: &str) -> Result<Option<Vec<usize>>, PatternError> {
        match self.press.clone() {
            Some(press) => self.draft_of(step, press),
            None => Ok(None),
        }
    }

    fn draft_of(&mut self, step: &str, press: Press) -> Result<Option<Vec<usize>>, PatternError> {
        let (dx, dy) = (press.to.0 - press.from.0, press.to.1 - press.from.1);
        if !press.on_surface || dx.hypot(dy) < THRESHOLD {
            return Ok(None);
        }
        let [ox, oy, _, _] = self.surface(step)?;
        let (fx, fy) = (f64::from(press.from.0 - ox), f64::from(press.from.1 - oy));
        let (tx, ty) = (f64::from(press.to.0 - ox), f64::from(press.to.1 - oy));
        let (left, top, right, bottom) = (fx.min(tx), fy.min(ty), fx.max(tx), fy.max(ty));
        let mut keys = press.base;
        for i in 0..self.n() {
            let [x, y, w, h] = self.rect(i, press.swapped);
            let touches = left < x + w && right > x && top < y + h && bottom > y;
            if self.p.items[i].selectable && touches && !keys.contains(&i) {
                keys.push(i);
            }
        }
        Ok(Some(keys))
    }

    fn focus_on(&mut self, key: &str, ring: bool) {
        self.focus = Some(Focus {
            key: key.to_owned(),
            ring,
        });
    }

    fn expect(&mut self, step: &str, heard: Option<String>) -> Result<(), PatternError> {
        let tree = self.run.settle(step)?;
        let draft = self.draft(step)?;
        self.surface_and_items(step, &tree, draft.as_deref())?;
        self.rectangle(step, &tree, draft.is_some())?;
        self.held(step, &tree)?;
        let now = said(&tree);
        let words = new_words(now.clone(), &self.heard);
        let read = words.map(|words| (words, said_politely(&tree)));
        self.run.check(
            &format!("{step}: what a reader hears, and whether politely"),
            heard.map(|words| (words, true)),
            read,
        )?;
        self.heard = now;
        match &self.focus {
            Some(focus) => self.run.focused(step, &focus.key, focus.ring),
            None => self.run.nothing_focused(step),
        }
    }

    fn surface_and_items(
        &mut self,
        step: &str,
        tree: &Value,
        touched: Option<&[usize]>,
    ) -> Result<(), PatternError> {
        let surface = self.run.keyed(step, tree, &self.p.surface_key)?;
        let role = surface["role"].as_str().unwrap_or_default();
        self.run
            .check(&format!("{step}: the surface's role"), GROUP, role)?;
        let name = surface["name"].as_str().unwrap_or_default();
        self.run.check(
            &format!("{step}: the surface's name"),
            self.p.name.as_str(),
            name,
        )?;
        type Read<'t> = (&'t str, &'t str, &'t str, bool, bool, bool);
        let read: Vec<Read> = all(surface, |n| n.get("key").is_some())
            .into_iter()
            .filter(|n| n["key"] != self.p.surface_key.as_str())
            .map(|item| {
                (
                    item["key"].as_str().unwrap_or_default(),
                    item["role"].as_str().unwrap_or_default(),
                    item["name"].as_str().unwrap_or_default(),
                    states(item).contains(&"checked"),
                    states(item).contains(&"disabled"),
                    item["description"] == self.p.touched_description.as_str(),
                )
            })
            .collect();
        let expected: Vec<Read> = (self.p.items.iter().enumerate())
            .map(|(i, item)| {
                (
                    item.key.as_str(),
                    CHECKBOX,
                    item.name.as_str(),
                    self.selection.contains(&i),
                    !item.selectable,
                    touched.is_some_and(|t| t.contains(&i)),
                )
            })
            .collect();
        self.run.check(
            &format!(
                "{step}: every keyed node in the surface, each item's role, name, checked and \
                 disabled state, and whether the rectangle touches it"
            ),
            expected,
            read,
        )?;
        let [ox, oy, _, _] = self.surface(step)?;
        for i in 0..self.n() {
            let (key, name, [x, y, w, h]) = {
                let item = &self.p.items[i];
                (
                    item.key.clone(),
                    item.name.clone(),
                    self.rect(i, self.swapped),
                )
            };
            let drawn = self.element(step, &key)?.map(|r| r.map(half));
            let expected = [ox + x as f32, oy + y as f32, w as f32, h as f32].map(half);
            self.run.check(
                &format!("{step}: {name} drawn where the fixture puts it"),
                Some(expected),
                drawn,
            )?;
        }
        Ok(())
    }

    fn rectangle(&mut self, step: &str, tree: &Value, drawn: bool) -> Result<(), PatternError> {
        let key = self.p.rectangle_key.clone();
        let read = all(tree, |n| n["key"] == key.as_str()).len();
        self.run.check(
            &format!("{step}: the rectangle is out of the accessibility tree"),
            0,
            read,
        )?;
        let expected = match (&self.press, drawn) {
            (Some(press), true) => {
                let (from, to) = (press.from, press.to);
                let left = from.0.min(to.0);
                let top = from.1.min(to.1);
                let size = ((to.0 - from.0).abs(), (to.1 - from.1).abs());
                Some([left, top, size.0, size.1].map(half))
            }
            _ => None,
        };
        let found = self.element(step, &key)?.map(|r| r.map(half));
        self.run.check(
            &format!("{step}: the rectangle drawn from the press to the pointer, or not drawn"),
            expected,
            found,
        )
    }

    fn held(&mut self, step: &str, tree: &Value) -> Result<(), PatternError> {
        let node = self.run.keyed(step, tree, &self.p.selection_key)?;
        let read = node["name"].as_str().unwrap_or_default().to_owned();
        let expected: Vec<&str> = (self.selection.iter())
            .map(|&i| self.p.items[i].name.as_str())
            .collect();
        self.run.check(
            &format!("{step}: the selection the app holds"),
            expected.join(", "),
            read,
        )
    }

    fn toggle(&mut self, at: usize) {
        match self.selection.iter().position(|&i| i == at) {
            Some(found) => {
                self.selection.remove(found);
            }
            None => self.selection.push(at),
        }
    }

    fn ax_click(&mut self, step: &str, key: &str) -> Result<(), PatternError> {
        let done = self.run.rt.accessibility_action(key, Ak::Click, None);
        self.run
            .check(&format!("{step}: whether {key} takes it"), true, done)?;
        self.run.rt.frame(FRAME);
        self.expect(step, None)
    }

    fn keyboard(&mut self) -> Result<(), PatternError> {
        let before = self.p.before_key.clone();
        self.run
            .focus("focus the control before the surface", &before)?;
        self.focus_on(&before, true);
        self.expect("focus the control before the surface", None)?;
        let selectable: Vec<usize> = (0..self.n())
            .filter(|&i| self.p.items[i].selectable)
            .collect();
        for (n, &at) in selectable.iter().enumerate() {
            let (key, name) = (self.p.items[at].key.clone(), self.p.items[at].name.clone());
            self.focus_on(&key, true);
            self.run.key(&format!("Tab onto {name}"), Key::Tab, PLAIN)?;
            self.expect(&format!("Tab onto {name}"), None)?;
            if n > 0 {
                continue;
            }
            for word in ["adds it", "takes it out"] {
                let step = format!("Space on {name} {word}");
                self.toggle(at);
                self.run.space(&step)?;
                self.expect(&step, None)?;
            }
            for word in ["adds it", "takes it out"] {
                self.toggle(at);
                self.ax_click(&format!("a reader's Click on {name} {word}"), &key)?;
            }
        }
        Ok(())
    }

    fn press_at(
        &mut self,
        step: &str,
        at: (f32, f32),
        on: Option<usize>,
        shift: bool,
    ) -> StepResult {
        if shift {
            self.run.rt.physical_input(PhysicalInput::Modifiers(SHIFT));
        }
        self.run.rt.pointer_move(at.0, at.1);
        self.run.rt.pointer_down(at.0, at.1);
        self.run.rt.frame(FRAME);
        if shift {
            self.run.rt.physical_input(PhysicalInput::Modifiers(PLAIN));
        }
        let base = match shift {
            true => self.selection.clone(),
            false => Vec::new(),
        };
        self.press = Some(Press {
            from: at,
            to: at,
            on_surface: on.is_none(),
            base,
            swapped: self.swapped,
        });
        self.focus = match on {
            Some(i) if self.p.items[i].selectable => Some(Focus {
                key: self.p.items[i].key.clone(),
                ring: false,
            }),
            _ => None,
        };
        self.expect(step, None)
    }

    fn pointer_to(&mut self, step: &str, at: (f32, f32)) -> StepResult {
        self.run.rt.pointer_move(at.0, at.1);
        self.run.rt.frame(FRAME);
        if let Some(press) = &mut self.press {
            press.to = at;
        }
        self.expect(step, None)
    }

    fn committed(&mut self, step: &str) -> Result<Option<String>, PatternError> {
        let draft = self.draft(step)?;
        self.press = None;
        match draft {
            Some(keys) if !self.refusing => {
                let heard = words(keys.len());
                self.selection = keys;
                Ok(Some(heard))
            }
            _ => Ok(None),
        }
    }

    fn release(&mut self, step: &str) -> StepResult {
        let at = self.press.as_ref().map(|p| p.to).unwrap_or_default();
        let heard = self.committed(step)?;
        self.run.rt.pointer_up(at.0, at.1);
        self.run.rt.frame(FRAME);
        self.expect(step, heard)
    }

    fn drag(
        &mut self,
        name: &str,
        from: (f32, f32),
        to: (f32, f32),
        on: Option<usize>,
        shift: bool,
    ) -> StepResult {
        self.press_at(&format!("press to {name}"), from, on, shift)?;
        for t in [0.5, 1.0] {
            let at = (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t);
            self.pointer_to(&format!("drag {:.0}% of the way to {name}", t * 100.0), at)?;
        }
        self.release(&format!("release the drag to {name}"))
    }

    fn around(&mut self) -> StepResult {
        let from = self.top_left("the top left corner")?;
        let to = self.middle("the second item's middle", 1)?;
        let name = format!("{}'s middle from the top left", self.p.items[1].name);
        self.drag(&name, from, to, None, false)?;
        let enough = self.selection.len() >= 2 && self.selection.len() < self.n();
        self.run.check(
            "fixture: the rectangle to the second item's middle selects two items or more and \
             leaves one out",
            true,
            enough,
        )
    }

    fn swapped_mid_drag(&mut self) -> StepResult {
        let swap = self.p.swap_key.clone();
        let (first, last) = (
            self.p.items[0].name.clone(),
            self.p.items[self.n() - 1].name.clone(),
        );
        let from = self.top_left("the top left corner")?;
        let to = self.middle("the second item's middle", 1)?;
        self.press_at(
            "press the top left corner to swap two items under",
            from,
            None,
            false,
        )?;
        self.swapped = true;
        self.ax_click(&format!("swap {first} and {last} while pressed"), &swap)?;
        let step = format!("drag to the second item's middle with {first} and {last} swapped");
        self.pointer_to(&step, to)?;
        let read = self.draft(&step)?;
        let now = match self.press.clone() {
            Some(press) => self.draft_of(
                &step,
                Press {
                    swapped: true,
                    ..press
                },
            )?,
            None => None,
        };
        self.run.check(
            "fixture: the swap changes which items the rectangle to the second item's middle \
             touches",
            true,
            read.is_some() && read != now,
        )?;
        self.release("release over the rects the press read")?;
        self.swapped = false;
        self.ax_click(&format!("swap {first} and {last} back"), &swap)
    }

    fn under_threshold(&mut self) -> StepResult {
        let from = self.top_left("the top left corner")?;
        self.press_at("press the top left corner", from, None, false)?;
        self.release("release it where it went down")?;
        self.press_at("press the top left corner again", from, None, false)?;
        let nudge = (from.0 + NUDGE as f32, from.1);
        self.pointer_to("move it 2 points", nudge)?;
        self.release("release it 2 points from where it went down")
    }

    fn started_on_an_item(&mut self) -> StepResult {
        let first_locked = (0..self.n()).find(|&i| !self.p.items[i].selectable);
        let first_locked = first_locked.unwrap_or_default();
        let to = self.bottom_right("the bottom right corner")?;
        for at in [0, first_locked] {
            let name = self.p.items[at].name.clone();
            let middle = self.middle(&format!("{name}'s middle"), at)?;
            let [x, y, _, h] = self.p.items[at].rect;
            let corner = self.in_window(&format!("{name}'s corner"), (x + 1.0, y + h - 1.0))?;
            for (place, from) in [("middle", middle), ("bottom left corner", corner)] {
                let step = format!("the bottom right corner from {name}'s {place}");
                self.drag(&step, from, to, Some(at), false)?;
            }
        }
        Ok(())
    }

    fn cancelled(&mut self) -> StepResult {
        let last = (0..self.n()).rev().find(|&i| self.p.items[i].selectable);
        let last = last.unwrap_or_default();
        for cancel in ["Escape", "a window blur"] {
            let from = self.bottom_right("the bottom right corner")?;
            let to = self.middle("the last selectable item's middle", last)?;
            self.press_at(&format!("press to draw until {cancel}"), from, None, false)?;
            self.pointer_to(&format!("drag until {cancel}"), to)?;
            let step = format!("{cancel} lets go of the rectangle");
            self.press = None;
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
            self.run.rt.pointer_up(to.0, to.1);
            self.run.rt.frame(FRAME);
            self.expect(&format!("the release after {cancel}"), None)?;
        }
        Ok(())
    }

    fn shift_adds(&mut self) -> StepResult {
        let last = (0..self.n()).rev().find(|&i| self.p.items[i].selectable);
        let last = last.unwrap_or_default();
        let before = self.selection.clone();
        let from = self.bottom_right("the bottom right corner")?;
        let to = self.middle("the last selectable item's middle", last)?;
        let name = format!("{} with Shift", self.p.items[last].name);
        self.drag(&name, from, to, None, true)?;
        let added = self.selection.len() > before.len() && self.selection.starts_with(&before);
        self.run.check(
            "fixture: the rectangle with Shift adds to what was selected",
            true,
            added,
        )
    }

    fn not_selectable(&mut self) -> StepResult {
        for at in (0..self.n()).filter(|&i| !self.p.items[i].selectable) {
            let name = self.p.items[at].name.clone();
            let from = self.top_left("the top left corner")?;
            let to = self.middle(&format!("{name}'s middle"), at)?;
            self.drag(&format!("{name}, which stays out"), from, to, None, false)?;
        }
        Ok(())
    }

    fn refused(&mut self) -> StepResult {
        let refuse = self.p.refuse_key.clone();
        self.refusing = true;
        self.ax_click("turn the app's refusal on", &refuse)?;
        let from = self.bottom_right("the bottom right corner")?;
        let to = self.middle("the first item's middle", 0)?;
        self.drag(
            "the first item, which the app refuses",
            from,
            to,
            None,
            false,
        )?;
        self.refusing = false;
        self.ax_click("turn the app's refusal off", &refuse)
    }

    fn one_frame(&mut self) -> StepResult {
        let last = (0..self.n()).rev().find(|&i| self.p.items[i].selectable);
        let last = last.unwrap_or_default();
        let from = self.top_left("the top left corner")?;
        let to = self.middle("the last selectable item's middle", last)?;
        let rt = &mut self.run.rt;
        rt.pointer_move(from.0, from.1);
        rt.pointer_down(from.0, from.1);
        rt.pointer_move(to.0, to.1);
        rt.pointer_up(to.0, to.1);
        rt.frame(FRAME);
        self.press = Some(Press {
            from,
            to,
            on_surface: true,
            base: Vec::new(),
            swapped: false,
        });
        self.focus = None;
        let step = "a press, a move and a release in one frame";
        let heard = self.committed(step)?;
        self.expect(step, heard)
    }

    fn edges(&mut self) -> StepResult {
        let [x, y, w, h] = self.p.items[0].rect;
        let name = self.p.items[0].name.clone();
        let ends = [
            ("left edge", (x, y + h + 1.0)),
            ("top edge", (x + w + 1.0, y)),
        ];
        for (edge, end) in ends {
            let from = self.top_left("the top left corner")?;
            let to = self.in_window(&format!("{name}'s {edge}"), end)?;
            self.drag(&format!("{name}'s {edge} only"), from, to, None, false)?;
            self.run.check(
                &format!("fixture: a rectangle that only meets {name}'s {edge} touches no item"),
                Vec::<usize>::new(),
                self.selection.clone(),
            )?;
        }
        Ok(())
    }
}
