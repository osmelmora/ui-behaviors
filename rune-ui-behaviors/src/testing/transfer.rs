use rune::rune_a11y::Action as Ak;
use rune::rune_json::Value;
use rune::{Key, Mods, Runtime};

use super::overlay::{PLAIN, PatternRun};
use super::{FRAME, PatternError, PatternReport, actions, all, bounds, new_words, said, states};
use super::{middle, with_set_sizes};

const LIST: &str = "list";
const LIST_ITEM: &str = "list-item";
const BUTTON: &str = "button";
const CHECKBOX: &str = "check-box";

/// Lists the user moves items between, between two focusable sentinels, by vercel's transfer
/// specs and its board example. The check drives the keys on each item's handle, an assistive
/// Click on it and pointer drags, and reads what a reader hears at each step in vercel's
/// English ("Picked up Boots, Closet, position 2 of 3."). It works out where each step puts the
/// item by vercel's rules and the limits the fixture states, never by asking the code under test.
///
/// The fixture shows the app's lists in the tree, as the name of an element. Only a drop the app
/// takes changes them. The app takes every drop while its refusal is off
/// ([`refuse_key`](Self::refuse_key)).
///
/// When the items have checkboxes ([`ExpectedTransferItem::select_key`]), the check last selects
/// two items and picks up a third, which moves alone. Then it selects every item and moves the
/// selection as a group, by the keys and by a drag, by vercel's rules: picking up a selected item
/// picks up every selected item that is enabled and that its list takes, from every list,
/// gathered into one block where the picked-up item is, in the app's order. The block moves as
/// one, a list takes it only when it takes every item of it that it doesn't hold, and a reader
/// hears "3 items" for the name.
///
/// The lists stand side by side in the window's direction, top-aligned and the same height, with
/// a gap of 4 points or more between each two, and each item is laid out in its list's column.
#[derive(Clone, Debug)]
pub struct TransferPattern {
    /// The row of lists. Every `list` node under it is one of [`lists`](Self::lists), in order.
    pub board_key: String,
    /// The lists in the app's order at the start, which Left and Right go through. At least
    /// three. The first holds three enabled items or more. The second takes an item from another
    /// list while it holds fewer than its [`most`](ExpectedList::most) other items, and holds one
    /// fewer at the start, so it takes one and then refuses. Every later list takes every item,
    /// and the last holds no item. Item names are unique across every list.
    pub lists: Vec<ExpectedList>,
    /// A focusable control before the row, in tree order.
    pub before_key: String,
    /// The focusable control after the row, where Tab out of the last handle lands.
    pub after_key: String,
    /// The window lays out right to left, which swaps Left and Right.
    pub rtl: bool,
    /// Named by the app's lists: each list's name, ": " and its items' names joined with ", ",
    /// the lists joined with "; ", such as "Closet: Jacket, Boots; Bag: Passport; Box: ".
    pub lists_key: String,
    /// A control, outside the Tab order between [`before_key`](Self::before_key) and
    /// [`after_key`](Self::after_key), whose assistive Click turns on the app's refusal of every
    /// drop, and a second Click turns it off.
    pub refuse_key: String,
    /// The copy that follows the pointer while it drags an item. It is drawn at the item's place
    /// moved by the pointer's travel, never in the accessibility tree, and gone once the drag
    /// ends.
    pub preview_key: String,
}

/// One list as the user should meet it.
#[derive(Clone, Debug)]
pub struct ExpectedList {
    /// The list's accessible name.
    pub name: String,
    /// The list takes an item from another list only while it holds fewer than this many other
    /// items in the app's lists, vercel's board rule. `None` takes every item.
    pub most: Option<usize>,
    /// Its items in the app's order at the start.
    pub items: Vec<ExpectedTransferItem>,
}

/// One item as the user should meet it.
#[derive(Clone, Debug)]
pub struct ExpectedTransferItem {
    /// The item, a `list-item` named [`name`](Self::name).
    pub key: String,
    /// The item's accessible name.
    pub name: String,
    /// Its handle, a `button` inside the item named [`handle_name`](Self::handle_name), and a
    /// Tab stop.
    pub handle_key: String,
    /// The handle's accessible name.
    pub handle_name: String,
    /// `false` for an item that can't be picked up, by key or by pointer. Its handle reads as
    /// disabled and takes no assistive Click.
    pub enabled: bool,
    /// A checkbox inside the item, the Tab stop just before its handle, whose press, by Space or
    /// a click, puts the item in the app's selection or takes it out, and which reads as checked
    /// while the item is in it. The app moves the selection with an item picked up when it holds
    /// that item, else the item alone, as vercel's `group` example does. Every item has one, or
    /// none does, and every checkbox starts unchecked.
    pub select_key: Option<String>,
}

pub(super) fn check<S: 'static>(
    rt: &mut Runtime<S>,
    p: &TransferPattern,
) -> Result<PatternReport, PatternError> {
    let mut c = TransferCheck::new(rt, p)?;
    c.expect("start", None)?;
    c.tab_order()?;
    c.within()?;
    c.escape()?;
    c.across()?;
    c.past_a_full_list_into_an_empty_one()?;
    c.refused()?;
    c.tab_out()?;
    c.focus_elsewhere()?;
    c.assistive_click()?;
    c.drag()?;
    c.drag_over_the_gaps()?;
    c.drag_cancelled()?;
    c.click()?;
    c.disabled()?;
    c.group()?;
    c.run.report.result()
}

type Id = (usize, usize);
type Board = Vec<Vec<Id>>;
type Spot = (f32, f32);

#[derive(Clone, Copy)]
enum Words {
    Grab,
    Move,
    Drop,
    Back,
}

fn space() -> Key {
    Key::Text(" ".into())
}

struct Focus {
    key: String,
    ring: bool,
}

struct TransferCheck<'a, 'p, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'p TransferPattern,
    app: Board,
    shown: Board,
    /// The items picked up, in the order they show, else empty.
    block: Vec<Id>,
    /// How many items the last pickup picked up, which a reader hears until the next one.
    count: usize,
    selected: Vec<Id>,
    focus: Option<Focus>,
    heard: String,
}

impl<'a, 'p, S: 'static> TransferCheck<'a, 'p, S> {
    fn new(rt: &'a mut Runtime<S>, p: &'p TransferPattern) -> Result<Self, PatternError> {
        let mut run = PatternRun::new(rt);
        let items = || p.lists.iter().flat_map(|l| &l.items);
        let mut names: Vec<&String> = items().map(|i| &i.name).collect();
        names.sort();
        names.dedup();
        run.check("fixture: unique item names", items().count(), names.len())?;
        let fits = p.lists.len() >= 3
            && p.lists[0].items.iter().filter(|i| i.enabled).count() >= 3
            && p.lists[1]
                .most
                .is_some_and(|most| most >= 1 && p.lists[1].items.len() == most - 1)
            && p.lists[2..].iter().all(|l| l.most.is_none())
            && p.lists[p.lists.len() - 1].items.is_empty();
        run.check(
            "fixture: three lists or more, three enabled items in the first, the second one item \
             short of its most, every later list taking every item, the last empty",
            true,
            fits,
        )?;
        let selectable = items().filter(|i| i.select_key.is_some()).count();
        run.check(
            "fixture: a checkbox in every item or in none",
            true,
            selectable == 0 || selectable == items().count(),
        )?;
        let tree = run.settle("start")?;
        let checked = (items().filter_map(|i| i.select_key.as_deref()))
            .filter(|&key| {
                !all(&tree, |n| n["key"] == key && states(n).contains(&"checked")).is_empty()
            })
            .count();
        run.check(
            "fixture: every checkbox unchecked at the start, as the check starts with no selection",
            0,
            checked,
        )?;
        let heard = said(&tree);
        let board: Board = (p.lists.iter().enumerate())
            .map(|(l, list)| (0..list.items.len()).map(|i| (l, i)).collect())
            .collect();
        Ok(TransferCheck {
            run,
            p,
            app: board.clone(),
            shown: board,
            block: Vec::new(),
            count: 1,
            selected: Vec::new(),
            focus: None,
            heard,
        })
    }

    fn item(&self, id: Id) -> &'p ExpectedTransferItem {
        &self.p.lists[id.0].items[id.1]
    }

    fn last(&self) -> usize {
        self.p.lists.len() - 1
    }

    fn place(&self, id: Id) -> (usize, usize) {
        (self.shown.iter().enumerate())
            .find_map(|(l, ids)| Some((l, ids.iter().position(|&i| i == id)?)))
            .unwrap_or_default()
    }

    fn first_enabled(&mut self, list: usize) -> Result<Id, PatternError> {
        let found = self.shown[list]
            .iter()
            .copied()
            .find(|&id| self.item(id).enabled);
        let step = format!("an enabled item in {}", self.p.lists[list].name);
        self.run.report.assertions += 1;
        found.ok_or(PatternError::Assertion {
            step,
            expected: "an enabled item".into(),
            observed: "none".into(),
        })
    }

    fn words(&self, words: Words, id: Id, board: &Board) -> Option<String> {
        let (list, at) = (board.iter().enumerate())
            .find_map(|(l, ids)| Some((l, ids.iter().position(|&i| i == id)?)))?;
        let name = match self.count {
            0 | 1 => self.item(id).name.clone(),
            count => format!("{count} items"),
        };
        let list_name = &self.p.lists[list].name;
        let place = format!("{list_name}, position {} of {}", at + 1, board[list].len());
        Some(match words {
            Words::Grab => format!("Picked up {name}, {place}."),
            Words::Move => format!("{name}, {place}."),
            Words::Drop => format!("Dropped {name} in {place}."),
            Words::Back => format!("Moved {name} back to {place}."),
        })
    }

    fn accepts(&self, id: Id, list: usize) -> bool {
        let others = self.app[list].iter().filter(|&&i| i != id).count();
        self.p.lists[list].most.is_none_or(|most| others < most)
    }

    /// Picks `id` up with what moves with it, gathered where it is in the app's lists.
    fn lift(&mut self, id: Id) {
        let group = match self.selected.contains(&id) {
            true => self.selected.clone(),
            false => vec![id],
        };
        let (from, at) = (self.app.iter().enumerate())
            .find_map(|(l, ids)| Some((l, ids.iter().position(|&i| i == id)?)))
            .unwrap_or_default();
        let joins = |l: usize, i: Id| {
            group.contains(&i) && self.item(i).enabled && (l == from || self.accepts(i, from))
        };
        let block: Vec<Id> = (self.app.iter().enumerate())
            .flat_map(|(l, ids)| ids.iter().map(move |&i| (l, i)))
            .filter(|&(l, i)| i == id || joins(l, i))
            .map(|(_, i)| i)
            .collect();
        let before = self.app[from][..at]
            .iter()
            .filter(|i| !block.contains(i))
            .count();
        let mut shown = self.app.clone();
        for ids in &mut shown {
            ids.retain(|i| !block.contains(i));
        }
        shown[from].splice(before..before, block.iter().copied());
        self.shown = shown;
        self.count = block.len();
        self.block = block;
    }

    /// Moves the block to `index` among the other items of `list`, when `list` takes every item
    /// of it that it doesn't hold.
    fn move_to(&mut self, list: usize, index: usize) -> bool {
        let block = self.block.clone();
        let takes = (block.iter()).all(|&i| self.shown[list].contains(&i) || self.accepts(i, list));
        if !takes {
            return false;
        }
        let mut next = self.shown.clone();
        for ids in &mut next {
            ids.retain(|i| !block.contains(i));
        }
        let at = index.min(next[list].len());
        next[list].splice(at..at, block);
        let moved = next != self.shown;
        if moved {
            self.shown = next;
        }
        moved
    }

    fn key_moves(&mut self, key: &Key, mods: Mods) -> bool {
        let Some(&first) = self.block.first() else {
            return false;
        };
        let (list, index) = self.place(first);
        let modified = mods.alt || mods.cmd || mods.ctrl || mods.logo;
        let on = match (key, self.p.rtl) {
            (Key::Right, false) | (Key::Left, true) => Some(true),
            (Key::Left, false) | (Key::Right, true) => Some(false),
            _ => None,
        };
        match key {
            Key::Up => self.move_to(list, index.saturating_sub(1)),
            Key::Down => self.move_to(list, index + 1),
            Key::Home => self.move_to(list, 0),
            Key::End => self.move_to(list, usize::MAX),
            _ => match on {
                Some(on) if !modified => {
                    let mut to = list;
                    loop {
                        let next = match on {
                            true => Some(to + 1).filter(|&t| t < self.shown.len()),
                            false => to.checked_sub(1),
                        };
                        let Some(next) = next else {
                            return false;
                        };
                        if self.move_to(next, index) {
                            return true;
                        }
                        to = next;
                    }
                }
                _ => false,
            },
        }
    }

    fn on(&self) -> Key {
        match self.p.rtl {
            false => Key::Right,
            true => Key::Left,
        }
    }

    fn back(&self) -> Key {
        match self.p.rtl {
            false => Key::Left,
            true => Key::Right,
        }
    }

    fn drop_shown(&mut self) {
        self.app = self.shown.clone();
        self.block.clear();
    }

    fn select_box(&self, id: Id) -> Option<String> {
        self.item(id).select_key.clone()
    }

    fn put_back(&mut self) {
        self.shown = self.app.clone();
        self.block.clear();
    }

    fn focus_on(&mut self, key: &str, ring: bool) {
        self.focus = Some(Focus {
            key: key.to_owned(),
            ring,
        });
    }

    fn expect(&mut self, step: &str, heard: Option<String>) -> Result<(), PatternError> {
        let tree = self.run.settle(step)?;
        self.lists(step, &tree)?;
        self.held(step, &tree)?;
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

    fn list_nodes<'t>(
        &mut self,
        step: &str,
        tree: &'t Value,
    ) -> Result<Vec<&'t Value>, PatternError> {
        let board = self.run.keyed(step, tree, &self.p.board_key)?;
        let lists = all(board, |n| n["role"] == LIST);
        let names: Vec<&str> = lists
            .iter()
            .map(|l| l["name"].as_str().unwrap_or(""))
            .collect();
        let expected: Vec<&str> = self.p.lists.iter().map(|l| l.name.as_str()).collect();
        self.run.check(
            &format!("{step}: the lists under the row, by role and name"),
            expected,
            names,
        )?;
        Ok(lists)
    }

    fn lists(&mut self, step: &str, tree: &Value) -> Result<(), PatternError> {
        let lists = self.list_nodes(step, tree)?;
        for (l, list) in lists.into_iter().enumerate() {
            let items = with_set_sizes(list, |n| n["role"] == LIST_ITEM);
            let read: Vec<(&str, &str, Option<u64>, Option<u64>)> = items
                .iter()
                .map(|(item, size)| {
                    let key = item["key"].as_str().unwrap_or_default();
                    let name = item["name"].as_str().unwrap_or_default();
                    (key, name, item["position"].as_u64(), *size)
                })
                .collect();
            let n = self.shown[l].len() as u64;
            let expected: Vec<(&str, &str, Option<u64>, Option<u64>)> = (self.shown[l].iter())
                .enumerate()
                .map(|(at, &id)| {
                    let item = self.item(id);
                    (
                        item.key.as_str(),
                        item.name.as_str(),
                        Some(at as u64 + 1),
                        Some(n),
                    )
                })
                .collect();
            let list_name = &self.p.lists[l].name;
            self.run.check(
                &format!("{step}: {list_name}'s items in the order shown, with their places"),
                expected,
                read,
            )?;
            for (at, &(node, _)) in items.iter().enumerate() {
                let item = self.item(self.shown[l][at]);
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
                let Some(select) = &item.select_key else {
                    continue;
                };
                let boxes = all(node, |b| b["key"] == select.as_str());
                let step = format!("{step}: {}'s checkbox inside it, checked", item.name);
                let read: Vec<(&str, bool)> = (boxes.iter())
                    .map(|b| {
                        (
                            b["role"].as_str().unwrap_or_default(),
                            states(b).contains(&"checked"),
                        )
                    })
                    .collect();
                let checked = self.selected.contains(&self.shown[l][at]);
                self.run.check(&step, vec![(CHECKBOX, checked)], read)?;
            }
        }
        Ok(())
    }

    fn held(&mut self, step: &str, tree: &Value) -> Result<(), PatternError> {
        let node = self.run.keyed(step, tree, &self.p.lists_key)?;
        let read = node["name"].as_str().unwrap_or_default().to_owned();
        let lists: Vec<String> = (self.app.iter().enumerate())
            .map(|(l, ids)| {
                let names: Vec<&str> = ids.iter().map(|&id| self.item(id).name.as_str()).collect();
                format!("{}: {}", self.p.lists[l].name, names.join(", "))
            })
            .collect();
        self.run.check(
            &format!("{step}: the lists the app holds"),
            lists.join("; "),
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

    fn key_move(&mut self, step: &str, id: Id, key: Key, mods: Mods) -> Result<(), PatternError> {
        let heard = match self.key_moves(&key, mods) {
            true => self.words(Words::Move, id, &self.shown),
            false => None,
        };
        self.key_with(step, key, mods, heard)
    }

    fn pick_up(&mut self, step: &str, id: Id, key: Key) -> Result<(), PatternError> {
        self.lift(id);
        let heard = self.words(Words::Grab, id, &self.shown);
        self.key(step, key, heard)
    }

    fn drop_it(&mut self, step: &str, id: Id) -> Result<(), PatternError> {
        self.drop_shown();
        let heard = self.words(Words::Drop, id, &self.app);
        self.key(step, space(), heard)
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

    fn focus_handle(&mut self, step: &str, id: Id) -> Result<(), PatternError> {
        let key = self.item(id).handle_key.clone();
        self.run.focus(step, &key)?;
        self.focus_on(&key, true);
        self.expect(step, None)
    }

    fn tab_order(&mut self) -> Result<(), PatternError> {
        let before = self.p.before_key.clone();
        self.run
            .focus("focus the control before the row", &before)?;
        self.focus_on(&before, true);
        self.expect("focus the control before the row", None)?;
        let handles: Vec<(String, String)> = (self.shown.iter().flatten())
            .flat_map(|&id| {
                let item = self.item(id);
                let select =
                    (item.select_key.clone()).map(|key| (format!("{}'s checkbox", item.name), key));
                select
                    .into_iter()
                    .chain([(format!("{}'s handle", item.name), item.handle_key.clone())])
            })
            .collect();
        for (name, handle) in &handles {
            self.focus_on(handle, true);
            self.key(&format!("Tab onto {name}"), Key::Tab, None)?;
        }
        let after = self.p.after_key.clone();
        self.focus_on(&after, true);
        self.key("Tab past the last handle", Key::Tab, None)?;
        let shift = Mods {
            shift: true,
            ..PLAIN
        };
        for (name, handle) in handles.iter().rev() {
            self.focus_on(handle, true);
            let step = format!("Shift-Tab back onto {name}");
            self.key_with(&step, Key::Tab, shift, None)?;
        }
        Ok(())
    }

    fn within(&mut self) -> Result<(), PatternError> {
        let id = self.first_enabled(0)?;
        self.focus_handle("focus an item of the first list", id)?;
        self.pick_up("Space picks it up", id, space())?;
        let (on, back) = (self.on(), self.back());
        let primary = Mods { cmd: true, ..PLAIN };
        let alt = Mods { alt: true, ..PLAIN };
        let ctrl = Mods {
            ctrl: true,
            ..PLAIN
        };
        self.key_move("⌘ with the arrow on moves nothing", id, on.clone(), primary)?;
        self.key_move("Alt with the arrow back moves nothing", id, back, alt)?;
        self.key_move("Control with the arrow on moves nothing", id, on, ctrl)?;
        self.key_move("Down moves it on in its list", id, Key::Down, PLAIN)?;
        self.key_move("Up moves it back", id, Key::Up, PLAIN)?;
        self.key_move("Home moves it first", id, Key::Home, PLAIN)?;
        self.key_move("Up at the top moves nothing", id, Key::Up, PLAIN)?;
        self.key_move("End moves it last", id, Key::End, PLAIN)?;
        self.key_move("Down at the bottom moves nothing", id, Key::Down, PLAIN)?;
        self.key_move("⌘ with Up still moves it", id, Key::Up, primary)?;
        self.drop_it("Space drops it", id)
    }

    fn escape(&mut self) -> Result<(), PatternError> {
        let id = self.first_enabled(0)?;
        self.focus_handle("focus an item to put back", id)?;
        self.pick_up("Enter picks it up", id, Key::Enter)?;
        self.key_move("Down moves it", id, Key::Down, PLAIN)?;
        let on = self.on();
        self.key_move("the arrow on moves it to the next list", id, on, PLAIN)?;
        self.put_back();
        let heard = self.words(Words::Back, id, &self.app);
        self.key("Escape puts it back", Key::Escape, heard)
    }

    fn across(&mut self) -> Result<(), PatternError> {
        let id = self.first_enabled(0)?;
        self.focus_handle("focus an item to move to the next list", id)?;
        self.pick_up("Space picks it up", id, space())?;
        let (on, back) = (self.on(), self.back());
        self.key_move(
            "the arrow on moves it to the second list",
            id,
            on.clone(),
            PLAIN,
        )?;
        self.run.check(
            "the arrow on moves it to the second list: its list",
            1,
            self.place(id).0,
        )?;
        self.key_move(
            "the arrow back moves it back to the first list",
            id,
            back,
            PLAIN,
        )?;
        self.key_move(
            "the arrow on moves it to the second list again",
            id,
            on,
            PLAIN,
        )?;
        self.drop_it("Space drops it in the second list, which is then full", id)
    }

    fn past_a_full_list_into_an_empty_one(&mut self) -> Result<(), PatternError> {
        let id = self.first_enabled(0)?;
        self.focus_handle("focus another item of the first list", id)?;
        self.pick_up("Space picks it up", id, space())?;
        let (on, back) = (self.on(), self.back());
        for _ in 1..self.p.lists.len() {
            if self.place(id).0 == self.last() {
                break;
            }
            let step = "the arrow on passes over the full list";
            self.key_move(step, id, on.clone(), PLAIN)?;
        }
        let last = self.last();
        self.run.check(
            "the arrow on reaches the last list, empty: its list and place",
            (last, 0),
            self.place(id),
        )?;
        let step = "the arrow back passes over the full list";
        self.key_move(step, id, back, PLAIN)?;
        self.key_move("the arrow on goes back to the last list", id, on, PLAIN)?;
        self.drop_it("Space drops it in the last list", id)
    }

    fn refused(&mut self) -> Result<(), PatternError> {
        let id = self.first_enabled(0)?;
        let refuse = self.p.refuse_key.clone();
        self.ax_click("turn the app's refusal on", &refuse, None)?;
        self.focus_handle("focus a handle to refuse its drop", id)?;
        self.pick_up("Space picks it up", id, space())?;
        let on = self.on();
        self.key_move("the arrow on moves it", id, on, PLAIN)?;
        self.put_back();
        let heard = self.words(Words::Back, id, &self.app);
        let step = "Space drops it, and the app's refusal puts it back";
        self.key(step, space(), heard)?;
        self.ax_click("turn the app's refusal off", &refuse, None)
    }

    /// Leaves an item up and moved to the last list, and says what a reader hears once it goes
    /// back.
    fn hold_one_in_the_last_list(&mut self) -> Result<Option<String>, PatternError> {
        let id = self.first_enabled(0)?;
        self.focus_handle("focus an item to move away from", id)?;
        self.pick_up("Space picks it up", id, space())?;
        let on = self.on();
        for _ in 1..self.p.lists.len() {
            if self.place(id).0 == self.last() {
                break;
            }
            self.key_move(
                "the arrow on moves it toward the last list",
                id,
                on.clone(),
                PLAIN,
            )?;
        }
        self.key_move("End moves it last in the last list", id, Key::End, PLAIN)?;
        self.put_back();
        Ok(self.words(Words::Back, id, &self.app))
    }

    fn tab_out(&mut self) -> Result<(), PatternError> {
        let heard = self.hold_one_in_the_last_list()?;
        let after = self.p.after_key.clone();
        self.focus_on(&after, true);
        self.key("Tab puts it back and moves on", Key::Tab, heard)
    }

    fn focus_elsewhere(&mut self) -> Result<(), PatternError> {
        let heard = self.hold_one_in_the_last_list()?;
        let before = self.p.before_key.clone();
        let step = "focus on another control puts it back and stays there";
        self.run.focus_at_once(step, &before)?;
        self.focus_on(&before, true);
        self.expect(step, heard)
    }

    fn assistive_click(&mut self) -> Result<(), PatternError> {
        let id = self.first_enabled(0)?;
        let handle = self.item(id).handle_key.clone();
        self.focus_on(&handle, true);
        self.lift(id);
        let heard = self.words(Words::Grab, id, &self.shown);
        let step = "an assistive Click on a handle focuses it and picks its item up";
        self.ax_click(step, &handle, heard)?;
        self.drop_shown();
        let heard = self.words(Words::Drop, id, &self.app);
        self.ax_click("another drops it", &handle, heard)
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

    fn list_rects(&mut self, step: &str) -> Result<Vec<[f32; 4]>, PatternError> {
        let tree = self.run.settle(step)?;
        let lists = self.list_nodes(step, &tree)?;
        Ok(lists.into_iter().map(bounds).collect())
    }

    fn grip(&mut self, step: &str, id: Id) -> Result<(f32, f32), PatternError> {
        let key = self.item(id).handle_key.clone();
        let rect = self.rect(step, &key)?;
        Ok(middle(rect))
    }

    fn point_in(
        &mut self,
        step: &str,
        id: Id,
        list: usize,
        index: usize,
    ) -> Result<(f32, f32), PatternError> {
        let lists = self.list_rects(step)?;
        let [x, y, w, _] = lists[list];
        let others: Vec<Id> = (self.shown[list].iter().copied())
            .filter(|&i| i != id && !self.block.contains(&i))
            .collect();
        let y = match (index.checked_sub(1), others.first()) {
            (Some(before), _) => {
                let key = self.item(others[before]).key.clone();
                middle(self.rect(step, &key)?).1 + 1.0
            }
            (None, Some(&first)) => {
                let key = self.item(first).key.clone();
                middle(self.rect(step, &key)?).1 - 1.0
            }
            (None, None) => y + 1.0,
        };
        Ok((x + w / 2.0, y))
    }

    fn index_at(&mut self, step: &str, id: Id, list: usize, y: f32) -> Result<usize, PatternError> {
        let others: Vec<Id> = (self.shown[list].iter().copied())
            .filter(|&i| i != id && !self.block.contains(&i))
            .collect();
        let mut index = 0;
        for other in others {
            let key = self.item(other).key.clone();
            if middle(self.rect(step, &key)?).1 < y {
                index += 1;
            }
        }
        Ok(index)
    }

    fn gap(
        &mut self,
        step: &str,
        a: usize,
        b: usize,
        y: f32,
    ) -> Result<(Spot, Spot), PatternError> {
        let lists = self.list_rects(step)?;
        let (ra, rb) = (lists[a], lists[b]);
        let (near_a, near_b) = match ra[0] < rb[0] {
            true => {
                let (from, to) = (ra[0] + ra[2], rb[0]);
                (from + (to - from) / 4.0, to - (to - from) / 4.0)
            }
            false => {
                let (from, to) = (rb[0] + rb[2], ra[0]);
                (to - (to - from) / 4.0, from + (to - from) / 4.0)
            }
        };
        let wide = (near_a - near_b).abs() * 2.0;
        self.run.check(
            &format!("{step}: a gap of 4 points or more"),
            true,
            wide >= 4.0,
        )?;
        Ok(((near_a, y), (near_b, y)))
    }

    fn press(&mut self, step: &str, at: (f32, f32), id: Id) -> Result<(), PatternError> {
        self.run.rt.pointer_move(at.0, at.1);
        self.run.rt.pointer_down(at.0, at.1);
        self.run.rt.frame(FRAME);
        let handle = self.item(id).handle_key.clone();
        self.focus_on(&handle, false);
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

    fn drag_into(
        &mut self,
        step: &str,
        id: Id,
        list: usize,
        index: usize,
        to: (f32, f32),
        starts: bool,
    ) -> Result<(), PatternError> {
        if starts {
            self.lift(id);
        }
        let heard = match self.move_to(list, index) {
            true => self.words(Words::Move, id, &self.shown),
            false if starts => self.words(Words::Grab, id, &self.shown),
            false => None,
        };
        self.pointer_to(to);
        self.expect(step, heard)
    }

    fn drag(&mut self) -> Result<(), PatternError> {
        let last = self.last();
        let id = self.first_enabled(last)?;
        let start = self.rect("the item to drag", &self.item(id).key.clone())?;
        let grip = self.grip("press the handle of the item in the last list", id)?;
        self.press("press the handle of the item in the last list", grip, id)?;
        self.no_copy("press the item's handle")?;
        let nudge = (grip.0, grip.1 + 2.0);
        self.pointer_to(nudge);
        self.expect("a 2-point move drags nothing", None)?;
        self.no_copy("a 2-point move drags nothing")?;
        let end = self.shown[0].len();
        let step = "drag it into the first list, below its last item's middle";
        let to = self.point_in(step, id, 0, end)?;
        self.drag_into(step, id, 0, end, to, true)?;
        self.copy_follows(step, start, (to.0 - grip.0, to.1 - grip.1))?;
        self.release(to);
        self.drop_shown();
        let heard = self.words(Words::Drop, id, &self.app);
        self.expect("release it there", heard)?;
        self.no_copy("release it there")
    }

    fn drag_over_the_gaps(&mut self) -> Result<(), PatternError> {
        let id = self.first_enabled(0)?;
        let grip = self.grip("press an item's handle in the first list", id)?;
        self.press("press an item's handle in the first list", grip, id)?;
        let step = "drag into the gap nearer the full second list";
        let (near_first, near_full) = self.gap(step, 0, 1, grip.1)?;
        let index = self.index_at(step, id, 1, grip.1)?;
        self.drag_into(step, id, 1, index, near_full, true)?;
        let step = "drag into the gap after the second list, nearer the third";
        let (_, near_third) = self.gap(step, 1, 2, grip.1)?;
        let index = self.index_at(step, id, 2, grip.1)?;
        self.drag_into(step, id, 2, index, near_third, false)?;
        self.run
            .check(&format!("{step}: its list"), 2, self.place(id).0)?;
        let step = "drag into the gap nearer the full list again";
        self.drag_into(step, id, 1, index, near_full, false)?;
        self.run
            .check(&format!("{step}: its list"), 2, self.place(id).0)?;
        let step = "drag into the gap nearer the first list";
        let index = self.index_at(step, id, 0, grip.1)?;
        self.drag_into(step, id, 0, index, near_first, false)?;
        self.run
            .check(&format!("{step}: its list"), 0, self.place(id).0)?;
        self.release(near_first);
        self.drop_shown();
        let heard = self.words(Words::Drop, id, &self.app);
        self.expect("release it where the last move showed it", heard)?;
        self.no_copy("release it where the last move showed it")
    }

    fn drag_cancelled(&mut self) -> Result<(), PatternError> {
        let id = self.first_enabled(0)?;
        for cancel in ["Escape", "a window blur"] {
            let grip = self.grip("press it", id)?;
            self.press("press it", grip, id)?;
            let last = self.last();
            let step = "drag it into the last list";
            let to = self.point_in(step, id, last, 0)?;
            self.drag_into(step, id, last, 0, to, true)?;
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
            let heard = self.words(Words::Back, id, &self.app);
            self.expect(&step, heard)?;
            self.no_copy(&step)?;
            self.release(to);
            self.expect(&format!("the release after {cancel}"), None)?;
        }
        Ok(())
    }

    fn click(&mut self) -> Result<(), PatternError> {
        let id = self.first_enabled(0)?;
        let grip = self.grip("click a handle", id)?;
        self.press("press it without moving", grip, id)?;
        self.release(grip);
        self.expect("release it where it went down", None)?;
        self.press("press it again", grip, id)?;
        let nudge = (grip.0 + 2.0, grip.1);
        self.pointer_to(nudge);
        self.expect("move it 2 points", None)?;
        self.release(nudge);
        self.expect("release it 2 points from where it went down", None)
    }

    fn disabled(&mut self) -> Result<(), PatternError> {
        let found = (self.shown.iter().flatten())
            .copied()
            .find(|&id| !self.item(id).enabled);
        let Some(id) = found else {
            return Ok(());
        };
        self.focus_handle("focus a disabled item's handle", id)?;
        self.key("Space on it picks nothing up", space(), None)?;
        let on = self.on();
        self.key("the arrow on then moves nothing", on, None)?;
        let grip = self.grip("press the disabled item's handle", id)?;
        self.press("press the disabled item's handle", grip, id)?;
        let (list, _) = self.place(id);
        let other = match list {
            0 => 1,
            _ => 0,
        };
        let step = "drag it into another list";
        let lists = self.list_rects(step)?;
        let to = middle(lists[other]);
        self.pointer_to(to);
        self.expect("a drag of it moves nothing", None)?;
        self.no_copy("a drag of it moves nothing")?;
        self.release(to);
        self.expect("its release drops nothing", None)
    }

    /// Moves the picked-up block on, list by list, until it is in the last list.
    fn on_to_the_last_list(&mut self, id: Id) -> Result<(), PatternError> {
        let on = self.on();
        for _ in 1..self.p.lists.len() {
            if self.place(id).0 == self.last() {
                break;
            }
            let step =
                "the arrow on moves the block on, past each list that doesn't take all of it";
            self.key_move(step, id, on.clone(), PLAIN)?;
        }
        let last = self.last();
        let step = "the arrow on reaches the last list: its list";
        self.run.check(step, last, self.place(id).0)
    }

    fn selected_in(&mut self, list: usize) -> Result<Id, PatternError> {
        let found = (self.shown[list].iter().copied())
            .find(|id| self.selected.contains(id) && self.item(*id).enabled);
        let step = format!("a selected enabled item in {}", self.p.lists[list].name);
        self.run.report.assertions += 1;
        found.ok_or(PatternError::Assertion {
            step,
            expected: "a selected enabled item".into(),
            observed: "none".into(),
        })
    }

    /// Focuses `id`'s checkbox and selects it with Space.
    fn select(&mut self, id: Id) -> Result<(), PatternError> {
        let (key, name) = (
            self.select_box(id).unwrap_or_default(),
            self.item(id).name.clone(),
        );
        let step = format!("focus {name}'s checkbox");
        self.run.focus(&step, &key)?;
        self.focus_on(&key, true);
        self.expect(&step, None)?;
        self.selected.push(id);
        self.key(&format!("Space selects {name}"), space(), None)
    }

    fn group(&mut self) -> Result<(), PatternError> {
        let every: Vec<Id> = self.app.iter().flatten().copied().collect();
        if every.iter().any(|&id| self.select_box(id).is_none()) {
            return Ok(());
        }
        let enabled: Vec<Id> = (every.iter().copied())
            .filter(|&id| self.item(id).enabled)
            .collect();
        if let [lone, a, b, ..] = enabled[..] {
            self.select(a)?;
            self.select(b)?;
            self.focus_handle("focus an unselected item's handle", lone)?;
            let step = "Space picks up an unselected item alone, while two others are selected";
            self.pick_up(step, lone, space())?;
            self.put_back();
            let heard = self.words(Words::Back, lone, &self.app);
            self.key("Escape puts it back", Key::Escape, heard)?;
        }
        for id in every {
            if !self.selected.contains(&id) {
                self.select(id)?;
            }
        }
        let id = self.selected_in(0)?;
        let refuse = self.p.refuse_key.clone();
        self.ax_click("turn the app's refusal on", &refuse, None)?;
        self.focus_handle("focus a selected item's handle in the first list", id)?;
        let step = "Space gathers the selection from every list into one block";
        self.pick_up(step, id, space())?;
        self.key_move("Down moves the block on in its list", id, Key::Down, PLAIN)?;
        self.key_move("Up moves it back", id, Key::Up, PLAIN)?;
        self.on_to_the_last_list(id)?;
        self.put_back();
        let heard = self.words(Words::Back, id, &self.app);
        let step = "Space drops the block, and the app's refusal puts every item of it back";
        self.key(step, space(), heard)?;
        self.ax_click("turn the app's refusal off", &refuse, None)?;
        let held_in_second = (self.shown[1].iter().copied())
            .find(|id| self.selected.contains(id) && self.item(*id).enabled);
        if let Some(held) = held_in_second {
            self.focus_handle("focus a selected item's handle in the second list", held)?;
            let step = "Space picks up the selected items the second list takes, and no other";
            self.pick_up(step, held, space())?;
            self.put_back();
            let heard = self.words(Words::Back, held, &self.app);
            self.key("Escape puts them back", Key::Escape, heard)?;
        }
        self.focus_handle("focus the first list's handle again", id)?;
        self.pick_up("Space gathers the block again", id, space())?;
        self.on_to_the_last_list(id)?;
        self.drop_it("Space drops the block in the last list", id)?;
        let step = "press a selected item's handle in the last list";
        let grip = self.grip(step, id)?;
        self.press(step, grip, id)?;
        let end = self.shown[0].len();
        let step = "drag the selection into the first list, below its last item's middle";
        let to = self.point_in(step, id, 0, end)?;
        self.drag_into(step, id, 0, end, to, true)?;
        self.release(to);
        self.drop_shown();
        let heard = self.words(Words::Drop, id, &self.app);
        self.expect("release the selection there", heard)?;
        self.no_copy("release the selection there")
    }
}
