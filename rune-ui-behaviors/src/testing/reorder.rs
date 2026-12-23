use rune::rune_a11y::Action as Ak;
use rune::rune_json::Value;
use rune::{Key, Mods, Runtime};

use super::overlay::{PLAIN, PatternRun};
use super::{ExpectedOrientation, PatternError, PatternReport, actions, all, new_words, said};
use super::{FRAME, states, with_set_sizes};

const LIST: &str = "list";
const LIST_ITEM: &str = "list-item";
const BUTTON: &str = "button";

/// A reorderable list between two focusable sentinels, by vercel's reorder specs. The check
/// drives the keys on each item's handle, an assistive Click on it and a pointer drag, and reads
/// what a reader hears at each step in vercel's English ("Picked up Apple, position 2 of 4.").
///
/// The fixture shows the app's order in the tree, as the name of an element, which joins its
/// items' names with ", ". Only a drop the app takes changes it. The app takes every drop while
/// its refusal is off ([`refuse_key`](Self::refuse_key)).
///
/// The items run along one axis with no gaps that matter, so a point one point past an item's
/// middle along the axis is inside the item after it.
#[derive(Clone, Debug)]
pub struct ReorderPattern {
    /// The list: a `list` named [`name`](Self::name).
    pub list_key: String,
    /// The list's accessible name.
    pub name: String,
    /// A focusable control before the list, in tree order.
    pub before_key: String,
    /// The focusable control after the list, where Tab out of the last handle lands.
    pub after_key: String,
    /// The items in the app's order at the start: at least three, names unique, and the first
    /// two and the last enabled.
    pub items: Vec<ExpectedReorderItem>,
    /// The axis the items run along. Down moves an item on in a vertical list, Right in a
    /// horizontal one, Left right to left.
    pub orientation: ExpectedOrientation,
    /// The window lays out right to left.
    pub rtl: bool,
    /// Named by the app's order.
    pub order_key: String,
    /// A control, outside the Tab order between [`before_key`](Self::before_key) and
    /// [`after_key`](Self::after_key), whose assistive Click turns on the app's refusal of every
    /// drop, and a second Click turns it off.
    pub refuse_key: String,
    /// The copy that follows the pointer while it drags an item: drawn at the item's place
    /// moved by the pointer's travel, never in the accessibility tree, and gone once the drag
    /// ends.
    pub preview_key: String,
    /// A press anywhere on an item drags it, not only on its handle. The check then presses the
    /// item's middle, which must be off its handle, and expects the press to take focus from
    /// where it was, as a press on content that takes no focus does.
    pub whole_item: bool,
}

/// One item as the user should meet it.
#[derive(Clone, Debug)]
pub struct ExpectedReorderItem {
    /// The item, a `list-item` named [`name`](Self::name).
    pub key: String,
    /// The item's accessible name.
    pub name: String,
    /// Its handle: a `button` inside the item named [`handle_name`](Self::handle_name), and a
    /// Tab stop.
    pub handle_key: String,
    /// The handle's accessible name.
    pub handle_name: String,
    /// `false` for an item that can't be picked up, by key or by pointer. Its handle reads as
    /// disabled and takes no assistive Click.
    pub enabled: bool,
}

pub(super) fn check<S: 'static>(
    rt: &mut Runtime<S>,
    p: &ReorderPattern,
) -> Result<PatternReport, PatternError> {
    let mut c = ReorderCheck::new(rt, p)?;
    c.expect("start", None)?;
    c.tab_order()?;
    c.keyboard()?;
    c.escape()?;
    c.home_and_end()?;
    c.tab_out()?;
    c.focus_elsewhere()?;
    c.refused()?;
    c.assistive_click()?;
    let landed = c.drag()?;
    c.drag_cancelled(landed)?;
    c.click()?;
    c.disabled()?;
    c.run.report.result()
}

fn grab(name: &str, at: usize, of: usize) -> Option<String> {
    Some(format!("Picked up {name}, position {at} of {of}."))
}

fn moved(name: &str, at: usize, of: usize) -> Option<String> {
    Some(format!("{name}, position {at} of {of}."))
}

fn dropped(name: &str, at: usize, of: usize) -> Option<String> {
    Some(format!("Dropped {name} at position {at} of {of}."))
}

fn back(name: &str, at: usize, of: usize) -> Option<String> {
    Some(format!("Moved {name} back to position {at} of {of}."))
}

fn space() -> Key {
    Key::Text(" ".into())
}

struct Focus {
    key: String,
    ring: bool,
}

struct Landed {
    position: usize,
}

struct ReorderCheck<'a, 'p, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'p ReorderPattern,
    shown_order: Vec<usize>,
    app_order: Vec<usize>,
    focus: Option<Focus>,
    heard: String,
}

impl<'a, 'p, S: 'static> ReorderCheck<'a, 'p, S> {
    fn new(rt: &'a mut Runtime<S>, p: &'p ReorderPattern) -> Result<Self, PatternError> {
        let mut run = PatternRun::new(rt);
        let mut names: Vec<_> = p.items.iter().map(|i| &i.name).collect();
        names.sort();
        names.dedup();
        run.check("fixture: unique item names", p.items.len(), names.len())?;
        let n = p.items.len();
        let enabled = n >= 3 && p.items[0].enabled && p.items[1].enabled && p.items[n - 1].enabled;
        run.check(
            "fixture: three items or more, the first two and the last enabled",
            true,
            enabled,
        )?;
        let tree = run.settle("start")?;
        let heard = said(&tree);
        Ok(ReorderCheck {
            run,
            p,
            shown_order: (0..n).collect(),
            app_order: (0..n).collect(),
            focus: None,
            heard,
        })
    }

    fn n(&self) -> usize {
        self.p.items.len()
    }

    fn item(&self, position: usize) -> &'p ExpectedReorderItem {
        &self.p.items[self.shown_order[position]]
    }

    fn forward(&self) -> Key {
        match (self.p.orientation, self.p.rtl) {
            (ExpectedOrientation::Vertical, _) => Key::Down,
            (ExpectedOrientation::Horizontal, false) => Key::Right,
            (ExpectedOrientation::Horizontal, true) => Key::Left,
        }
    }

    fn backward(&self) -> Key {
        match (self.p.orientation, self.p.rtl) {
            (ExpectedOrientation::Vertical, _) => Key::Up,
            (ExpectedOrientation::Horizontal, false) => Key::Left,
            (ExpectedOrientation::Horizontal, true) => Key::Right,
        }
    }

    fn across(&self) -> Key {
        match self.p.orientation {
            ExpectedOrientation::Vertical => Key::Right,
            ExpectedOrientation::Horizontal => Key::Down,
        }
    }

    fn show_moved(&mut self, from: usize, to: usize) {
        let item = self.shown_order.remove(from);
        self.shown_order.insert(to, item);
    }

    fn drop_shown(&mut self) {
        self.app_order = self.shown_order.clone();
    }

    fn put_back(&mut self) {
        self.shown_order = self.app_order.clone();
    }

    fn focus_on(&mut self, key: &str, ring: bool) {
        self.focus = Some(Focus {
            key: key.to_owned(),
            ring,
        });
    }

    fn expect(&mut self, step: &str, heard: Option<String>) -> Result<(), PatternError> {
        let tree = self.run.settle(step)?;
        self.list(step, &tree)?;
        self.order(step, &tree)?;
        let now = said(&tree);
        let words = new_words(now.clone(), &self.heard);
        self.run
            .check(&format!("{step}: what a reader hears"), heard, words)?;
        self.heard = now;
        match &self.focus {
            Some(focus) => self.run.focused(step, &focus.key, focus.ring)?,
            None => self.run.nothing_focused(step)?,
        }
        let preview = all(&tree, |n| n["key"] == self.p.preview_key.as_str()).len();
        self.run
            .check(&format!("{step}: the copy in the tree"), 0, preview)
    }

    fn list(&mut self, step: &str, tree: &Value) -> Result<(), PatternError> {
        let list = self.run.keyed(step, tree, &self.p.list_key)?;
        let role = list["role"].as_str().unwrap_or_default();
        self.run
            .check(&format!("{step}: the list's role"), LIST, role)?;
        let name = list["name"].as_str().unwrap_or_default();
        self.run.check(
            &format!("{step}: the list's name"),
            self.p.name.as_str(),
            name,
        )?;
        let items = with_set_sizes(list, |n| n["role"] == LIST_ITEM);
        let read: Vec<(&str, &str, Option<u64>, Option<u64>)> = items
            .iter()
            .map(|(item, size)| {
                let key = item["key"].as_str().unwrap_or_default();
                let name = item["name"].as_str().unwrap_or_default();
                (key, name, item["position"].as_u64(), *size)
            })
            .collect();
        let n = self.n() as u64;
        let expected: Vec<(&str, &str, Option<u64>, Option<u64>)> = (0..self.n())
            .map(|at| {
                let item = self.item(at);
                (
                    item.key.as_str(),
                    item.name.as_str(),
                    Some(at as u64 + 1),
                    Some(n),
                )
            })
            .collect();
        self.run.check(
            &format!("{step}: the items in the order shown, with their places"),
            expected,
            read,
        )?;
        for (at, &(node, _)) in items.iter().enumerate() {
            let item = self.item(at);
            let handles = all(node, |h| h["key"] == item.handle_key.as_str());
            self.run.check(
                &format!("{step}: {}'s handle inside it", item.name),
                1,
                handles.len(),
            )?;
            let handle = handles[0];
            let read = (
                handle["role"].as_str().unwrap_or_default(),
                handle["name"].as_str().unwrap_or_default(),
                states(handle).contains(&"disabled"),
                actions(handle).contains(&"click"),
            );
            self.run.check(
                &format!(
                    "{step}: {}'s handle, disabled and taking a click",
                    item.name
                ),
                (
                    BUTTON,
                    item.handle_name.as_str(),
                    !item.enabled,
                    item.enabled,
                ),
                read,
            )?;
        }
        Ok(())
    }

    fn order(&mut self, step: &str, tree: &Value) -> Result<(), PatternError> {
        let node = self.run.keyed(step, tree, &self.p.order_key)?;
        let read = node["name"].as_str().unwrap_or_default().to_owned();
        let names: Vec<&str> = self
            .app_order
            .iter()
            .map(|&i| self.p.items[i].name.as_str())
            .collect();
        self.run.check(
            &format!("{step}: the order the app holds"),
            names.join(", "),
            read,
        )
    }

    fn key(&mut self, step: &str, key: Key, heard: Option<String>) -> Result<(), PatternError> {
        self.key_with(step, key, PLAIN, heard)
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

    fn ax_click(
        &mut self,
        step: &str,
        key: &str,
        heard: Option<String>,
    ) -> Result<(), PatternError> {
        let took = self.run.rt.accessibility_action(key, Ak::Click, None);
        self.run
            .check(&format!("{step}: {key} takes it"), true, took)?;
        self.run.rt.frame(FRAME);
        self.expect(step, heard)
    }

    fn focus_handle(&mut self, step: &str, position: usize) -> Result<(), PatternError> {
        let key = self.item(position).handle_key.clone();
        self.run.focus(step, &key)?;
        self.focus_on(&key, true);
        self.expect(step, None)
    }

    fn tab_order(&mut self) -> Result<(), PatternError> {
        let before = self.p.before_key.clone();
        self.run
            .focus("focus the control before the list", &before)?;
        self.focus_on(&before, true);
        self.expect("focus the control before the list", None)?;
        for at in 0..self.n() {
            let step = format!("Tab onto {}'s handle", self.item(at).name);
            self.focus_on(&self.item(at).handle_key.clone(), true);
            self.key(&step, Key::Tab, None)?;
        }
        let after = self.p.after_key.clone();
        self.focus_on(&after, true);
        self.key("Tab past the last handle", Key::Tab, None)?;
        for at in (0..self.n()).rev() {
            let step = format!("Shift-Tab back onto {}'s handle", self.item(at).name);
            self.focus_on(&self.item(at).handle_key.clone(), true);
            self.key_with(
                &step,
                Key::Tab,
                Mods {
                    shift: true,
                    ..PLAIN
                },
                None,
            )?;
        }
        Ok(())
    }

    fn keyboard(&mut self) -> Result<(), PatternError> {
        let n = self.n();
        self.focus_handle("focus the second handle", 1)?;
        let name = self.item(1).name.clone();
        self.key("Space picks the second item up", space(), grab(&name, 2, n))?;
        let across = self.across();
        self.key("the arrow across the list moves nothing", across, None)?;
        let primary = Mods { cmd: true, ..PLAIN };
        let forward = self.forward();
        self.key_with(
            "⌘ with the arrow moves nothing",
            forward.clone(),
            primary,
            None,
        )?;
        self.show_moved(1, 2);
        self.key(
            "the arrow along the list moves it on",
            forward,
            moved(&name, 3, n),
        )?;
        self.drop_shown();
        self.key("Space drops it", space(), dropped(&name, 3, n))
    }

    fn escape(&mut self) -> Result<(), PatternError> {
        let n = self.n();
        let name = self.item(2).name.clone();
        self.key("Space picks it up again", space(), grab(&name, 3, n))?;
        self.show_moved(2, 1);
        let backward = self.backward();
        self.key("the arrow back moves it back", backward, moved(&name, 2, n))?;
        self.put_back();
        self.key("Escape puts it back", Key::Escape, back(&name, 3, n))
    }

    fn home_and_end(&mut self) -> Result<(), PatternError> {
        let n = self.n();
        let name = self.item(2).name.clone();
        self.key("Enter picks it up", Key::Enter, grab(&name, 3, n))?;
        self.show_moved(2, 0);
        self.key("Home moves it first", Key::Home, moved(&name, 1, n))?;
        let backward = self.backward();
        self.key("the arrow back at the start moves nothing", backward, None)?;
        self.show_moved(0, n - 1);
        self.key("End moves it last", Key::End, moved(&name, n, n))?;
        let forward = self.forward();
        self.key("the arrow on at the end moves nothing", forward, None)?;
        self.drop_shown();
        self.key("Enter drops it", Key::Enter, dropped(&name, n, n))
    }

    /// Leaves an item up and moved last, and says what a reader hears once it goes back.
    fn hold_one_last(&mut self) -> Result<Option<String>, PatternError> {
        let n = self.n();
        let found = (0..n - 1).rev().find(|&at| self.item(at).enabled);
        self.run
            .check("an enabled item before the last", true, found.is_some())?;
        let at = found.unwrap_or_default();
        let name = self.item(at).name.clone();
        self.focus_handle("focus an item before the last", at)?;
        self.key("Space picks it up", space(), grab(&name, at + 1, n))?;
        self.show_moved(at, n - 1);
        self.key("End moves it last", Key::End, moved(&name, n, n))?;
        self.put_back();
        Ok(back(&name, at + 1, n))
    }

    fn tab_out(&mut self) -> Result<(), PatternError> {
        let heard = self.hold_one_last()?;
        let after = self.p.after_key.clone();
        self.focus_on(&after, true);
        self.key("Tab puts it back and moves on", Key::Tab, heard)
    }

    fn focus_elsewhere(&mut self) -> Result<(), PatternError> {
        let heard = self.hold_one_last()?;
        let before = self.p.before_key.clone();
        let step = "focus on another control puts it back and stays there";
        self.run.focus_at_once(step, &before)?;
        self.focus_on(&before, true);
        self.expect(step, heard)
    }

    fn refused(&mut self) -> Result<(), PatternError> {
        let n = self.n();
        let found = (0..n - 1).find(|&at| self.item(at).enabled);
        self.run
            .check("an enabled item with one after it", true, found.is_some())?;
        let at = found.unwrap_or_default();
        let name = self.item(at).name.clone();
        let refuse = self.p.refuse_key.clone();
        self.ax_click("turn the app's refusal on", &refuse, None)?;
        self.focus_handle("focus a handle to refuse its drop", at)?;
        self.key("Space picks it up", space(), grab(&name, at + 1, n))?;
        self.show_moved(at, at + 1);
        let forward = self.forward();
        self.key(
            "the arrow along the list moves it on",
            forward,
            moved(&name, at + 2, n),
        )?;
        self.put_back();
        self.key(
            "Space drops it, and the app's refusal puts it back",
            space(),
            back(&name, at + 1, n),
        )?;
        self.ax_click("turn the app's refusal off", &refuse, None)
    }

    fn assistive_click(&mut self) -> Result<(), PatternError> {
        let n = self.n();
        let found = (0..n).find(|&at| self.item(at).enabled);
        self.run.check("an enabled item", true, found.is_some())?;
        let at = found.unwrap_or_default();
        let item = self.item(at);
        let (name, handle) = (item.name.clone(), item.handle_key.clone());
        self.focus_handle("focus a handle to click", at)?;
        self.ax_click(
            "an assistive Click on the handle picks its item up",
            &handle,
            grab(&name, at + 1, n),
        )?;
        self.ax_click("another drops it", &handle, dropped(&name, at + 1, n))
    }

    fn disabled(&mut self) -> Result<(), PatternError> {
        let Some(at) = (0..self.n()).find(|&at| !self.item(at).enabled) else {
            return Ok(());
        };
        let n = self.n();
        self.focus_handle("focus a disabled item's handle", at)?;
        self.key("Space on it picks nothing up", space(), None)?;
        let forward = self.forward();
        self.key("the arrow along the list then moves nothing", forward, None)?;
        let grip = self.grip("press the disabled item", at)?;
        self.press("press the disabled item", grip, at)?;
        let neighbour = if at + 1 < n { at + 1 } else { at - 1 };
        let to = self.past_middle("drag it past its neighbour", neighbour, grip)?;
        self.pointer_to(to);
        self.expect("a drag of it moves nothing", None)?;
        self.no_copy("a drag of it moves nothing")?;
        self.run.rt.pointer_up(to.0, to.1);
        self.run.rt.frame(FRAME);
        self.expect("its release drops nothing", None)?;
        let (from, key) = match (at.checked_sub(1), at + 1 < n) {
            (Some(before), _) if self.item(before).enabled => (before, self.forward()),
            (_, true) if self.item(at + 1).enabled => (at + 1, self.backward()),
            _ => return Ok(()),
        };
        self.focus_handle("focus the handle beside it", from)?;
        let name = self.item(from).name.clone();
        self.key(
            "Space picks that item up",
            space(),
            grab(&name, from + 1, n),
        )?;
        self.show_moved(from, at);
        self.key(
            "it moves past the disabled item",
            key,
            moved(&name, at + 1, n),
        )?;
        self.drop_shown();
        self.key("Space drops it there", space(), dropped(&name, at + 1, n))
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

    fn grip(&mut self, step: &str, position: usize) -> Result<(f32, f32), PatternError> {
        let item = self.item(position);
        let key = match self.p.whole_item {
            true => item.key.clone(),
            false => item.handle_key.clone(),
        };
        let [x, y, w, h] = self.rect(step, &key)?;
        Ok((x + w / 2.0, y + h / 2.0))
    }

    fn past_middle(
        &mut self,
        step: &str,
        position: usize,
        from: (f32, f32),
    ) -> Result<(f32, f32), PatternError> {
        let key = self.item(position).key.clone();
        let [x, y, w, h] = self.rect(step, &key)?;
        Ok(match (self.p.orientation, self.p.rtl) {
            (ExpectedOrientation::Vertical, _) => (from.0, y + h / 2.0 + 1.0),
            (ExpectedOrientation::Horizontal, false) => (x + w / 2.0 + 1.0, from.1),
            (ExpectedOrientation::Horizontal, true) => (x + w / 2.0 - 1.0, from.1),
        })
    }

    fn nudge(&self, grip: (f32, f32)) -> (f32, f32) {
        match (self.p.orientation, self.p.rtl) {
            (ExpectedOrientation::Vertical, _) => (grip.0, grip.1 + 2.0),
            (ExpectedOrientation::Horizontal, false) => (grip.0 + 2.0, grip.1),
            (ExpectedOrientation::Horizontal, true) => (grip.0 - 2.0, grip.1),
        }
    }

    fn press(&mut self, step: &str, at: (f32, f32), position: usize) -> Result<(), PatternError> {
        self.run.rt.pointer_move(at.0, at.1);
        self.run.rt.pointer_down(at.0, at.1);
        self.run.rt.frame(FRAME);
        match self.p.whole_item {
            true => self.focus = None,
            false => {
                let handle = self.item(position).handle_key.clone();
                self.focus_on(&handle, false);
            }
        }
        self.expect(step, None)
    }

    fn pointer_to(&mut self, at: (f32, f32)) {
        self.run.rt.pointer_move(at.0, at.1);
        self.run.rt.frame(FRAME);
    }

    fn copy_follows(
        &mut self,
        step: &str,
        start: [f32; 4],
        travel: (f32, f32),
    ) -> Result<(), PatternError> {
        let key = self.p.preview_key.clone();
        let drawn = self.rect(step, &key)?;
        let half = |v: f32| (v * 2.0).round() / 2.0;
        let expected = [start[0] + travel.0, start[1] + travel.1, start[2], start[3]].map(half);
        self.run.check(
            &format!("{step}: the copy at the item's place moved by the pointer's travel"),
            expected,
            drawn.map(half),
        )
    }

    fn no_copy(&mut self, step: &str) -> Result<(), PatternError> {
        let key = self.p.preview_key.clone();
        let drawn = (self.run.rt.elements().into_iter())
            .filter(|e| e.key.as_deref() == Some(key.as_str()) && !e.exiting)
            .count();
        self.run.check(&format!("{step}: no copy drawn"), 0, drawn)
    }

    fn drag(&mut self) -> Result<Landed, PatternError> {
        let n = self.n();
        let found = (0..n.saturating_sub(2)).find(|&at| self.item(at).enabled);
        self.run
            .check("an enabled item with two after it", true, found.is_some())?;
        let at = found.unwrap_or_default();
        let name = self.item(at).name.clone();
        let start = self.rect("the item to drag", &self.item(at).key.clone())?;
        let grip = self.grip("press the item", at)?;
        self.press("press the item", grip, at)?;
        self.no_copy("press the item")?;
        self.pointer_to(self.nudge(grip));
        self.expect("a 2-point move drags nothing", None)?;
        self.no_copy("a 2-point move drags nothing")?;
        let to = self.past_middle("drag past the next item", at + 1, grip)?;
        self.pointer_to(to);
        self.show_moved(at, at + 1);
        self.expect("drag past the next item's middle", moved(&name, at + 2, n))?;
        let travel = (to.0 - grip.0, to.1 - grip.1);
        self.copy_follows("drag past the next item's middle", start, travel)?;
        self.run.rt.pointer_up(to.0, to.1);
        self.run.rt.frame(FRAME);
        self.drop_shown();
        self.expect("release it there", dropped(&name, at + 2, n))?;
        self.no_copy("release it there")?;
        Ok(Landed { position: at + 1 })
    }

    fn drag_cancelled(&mut self, landed: Landed) -> Result<(), PatternError> {
        let (n, at) = (self.n(), landed.position);
        let name = self.item(at).name.clone();
        for cancel in ["Escape", "a window blur"] {
            let grip = self.grip("press it again", at)?;
            self.press("press it again", grip, at)?;
            let to = self.past_middle("drag past the item after it", at + 1, grip)?;
            self.pointer_to(to);
            self.show_moved(at, at + 1);
            self.expect("drag past the item after it", moved(&name, at + 2, n))?;
            self.put_back();
            let step = format!("{cancel} puts it back");
            match cancel {
                "Escape" => {
                    let escape = rune::KeyEvent {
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
            self.expect(&step, back(&name, at + 1, n))?;
            self.no_copy(&step)?;
            self.run.rt.pointer_up(to.0, to.1);
            self.run.rt.frame(FRAME);
            self.expect(&format!("the release after {cancel}"), None)?;
        }
        Ok(())
    }

    fn click(&mut self) -> Result<(), PatternError> {
        let found = (0..self.n()).find(|&at| self.item(at).enabled);
        self.run
            .check("an enabled item to click", true, found.is_some())?;
        let at = found.unwrap_or_default();
        let grip = self.grip("click an item", at)?;
        self.press("press it without moving", grip, at)?;
        self.run.rt.pointer_up(grip.0, grip.1);
        self.run.rt.frame(FRAME);
        self.expect("release it where it went down", None)?;
        self.press("press it again", grip, at)?;
        let nudge = self.nudge(grip);
        self.pointer_to(nudge);
        self.expect("move it 2 points", None)?;
        self.run.rt.pointer_up(nudge.0, nudge.1);
        self.run.rt.frame(FRAME);
        self.expect("release it 2 points from where it went down", None)
    }
}
