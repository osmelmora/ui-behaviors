use rune::rune_a11y::Action as Ak;
use rune::rune_json::Value;
use rune::{Key, Mods, Runtime};

use super::overlay::{PLAIN, PatternRun};
use super::{FRAME, PatternError, PatternReport, actions, all, new_words, said, states};

const TREE: &str = "tree";
const TREE_ITEM: &str = "tree-item";
const BUTTON: &str = "button";

/// A tree whose items a handle moves, between two focusable sentinels, by vercel's tree reorder
/// specs and its `createTreeReorder` rules. The check drives the keys on each row's handle, an
/// assistive Click on it and a pointer drag, and reads what a reader hears at each step in
/// vercel's English ("Picked up Site, level 2 in Projects, position 1 of 2.").
///
/// The check keeps its own copy of the rows and moves it by vercel's rules, read from its
/// source: an item moves with the rows under it, among the rows that show, no deeper than a
/// child of the row above it and no shallower than the row below it, at the depth it aims for,
/// with no row of it deeper than [`max_depth`](Self::max_depth). So no move changes the parent of
/// a row outside the item's block: where the row below is too deep for the block to go as deep,
/// the block doesn't go, and Up and Down step past the place.
///
/// The fixture shows the app's rows in the tree as the name of an element
/// ([`outline_key`](Self::outline_key)). Only a drop the app takes changes them. The app takes
/// every drop while its refusal is off ([`refuse_key`](Self::refuse_key)).
///
/// The rows are stacked with no gaps that matter, so a point one point below a row's middle is
/// above the middle of the row under it.
#[derive(Clone, Debug)]
pub struct TreeReorderPattern {
    /// The tree: a `tree` named [`name`](Self::name), with every row that shows as a `treeitem`
    /// child.
    pub tree_key: String,
    /// The tree's accessible name.
    pub name: String,
    /// A focusable control before the tree, in tree order.
    pub before_key: String,
    /// The focusable control after the tree, where Tab out of the last handle lands.
    pub after_key: String,
    /// The rows in the app's order at the start, each at its depth: names unique, the first at
    /// depth 0 and each at most one level deeper than the row above it. The first row is
    /// enabled, at depth 0 with no rows under it, and the second has rows under it and isn't
    /// collapsed, so Down takes the first row into it. A later row is collapsed with rows under
    /// it and isn't under a collapsed row. One row that shows is disabled. The last row is
    /// enabled. Some place between two rows that show takes the first row both at depth 0 and
    /// one level deeper, so a drag goes there beside a row and into it.
    pub rows: Vec<ExpectedTreeReorderRow>,
    /// The deepest any row of a moving item can go, from 0, as the app's
    /// `ui_behaviors::TreeReorder::with_max_depth` says. With a limit, Right on the last row
    /// meets it before the rows around the row stop it. Where the limit leaves an enabled row with
    /// rows under it a place it can't go and one past that where it can, the check steps the row
    /// past it.
    pub max_depth: Option<usize>,
    /// How far a drag goes sideways for a level, in points, as the app's
    /// `ui_behaviors::TreeReorder::with_indent` says.
    pub indent: f32,
    /// The window lays out right to left, so Left moves an item in and Right moves it out, and a
    /// drag goes in to the left.
    pub rtl: bool,
    /// Named by the app's rows, one per line, each its name after two spaces per level of
    /// depth.
    pub outline_key: String,
    /// A control, outside the Tab order between [`before_key`](Self::before_key) and
    /// [`after_key`](Self::after_key), whose assistive Click turns on the app's refusal of every
    /// drop, and a second Click turns it off.
    pub refuse_key: String,
    /// The copy that follows the pointer while it drags an item: drawn at the item's row moved
    /// by the pointer's travel, never in the accessibility tree, and gone once the drag ends.
    pub preview_key: String,
}

/// One row as the user should meet it.
#[derive(Clone, Debug)]
pub struct ExpectedTreeReorderRow {
    /// The row, a `treeitem` named [`name`](Self::name).
    pub key: String,
    /// The row's accessible name.
    pub name: String,
    /// Its handle: a `button` inside the row named [`handle_name`](Self::handle_name), and a
    /// Tab stop.
    pub handle_key: String,
    /// The handle's accessible name.
    pub handle_name: String,
    /// How deep the row is at the start, 0 at the top level.
    pub depth: usize,
    /// `false` for an item that can't be picked up, by key or by pointer. Its handle reads as
    /// disabled and takes no assistive Click.
    pub enabled: bool,
    /// The row hides the rows under it, which read as `collapsed` on it.
    pub collapsed: bool,
}

pub(super) fn check<S: 'static>(
    rt: &mut Runtime<S>,
    p: &TreeReorderPattern,
) -> Result<PatternReport, PatternError> {
    let mut c = Check::new(rt, p)?;
    c.expect("start", None)?;
    c.tab_order()?;
    c.keyboard()?;
    c.escape()?;
    c.home_and_end()?;
    c.tab_out()?;
    c.focus_elsewhere()?;
    c.collapsed()?;
    c.max_depth()?;
    c.past_a_closed_place()?;
    c.refused()?;
    c.assistive_click()?;
    c.disabled()?;
    c.drag()?;
    c.drag_cancelled()?;
    c.click()?;
    c.run.report.result()
}

#[derive(Clone, Debug, PartialEq)]
struct Line {
    item: usize,
    depth: usize,
}

#[derive(Clone, Copy, PartialEq)]
enum Said {
    Grab,
    Move,
    Drop,
    Back,
}

#[derive(Clone, Copy)]
enum Motion {
    Up,
    Down,
    Home,
    End,
    In,
    Out,
}

#[derive(Default)]
struct Placed {
    /// The rows changed, so a reader hears where the item went, and an arrow in or out a level
    /// resets the depth the keys aim for.
    moved: bool,
    limited: bool,
}

#[derive(Clone)]
struct Draft {
    block: Vec<usize>,
    rows: Vec<Line>,
    aimed_depth: usize,
}

fn subtree_end(rows: &[Line], at: usize) -> usize {
    let mut end = at + 1;
    while end < rows.len() && rows[end].depth > rows[at].depth {
        end += 1;
    }
    end
}

struct Place {
    parent: Option<usize>,
    position: usize,
    set_size: usize,
}

fn place_of(rows: &[Line], at: usize) -> Place {
    let depth = rows[at].depth;
    let parent = (0..at).rev().find(|&i| rows[i].depth < depth);
    let (mut position, mut set_size) = (0, 0);
    let mut i = parent.map_or(0, |p| p + 1);
    while i < rows.len() && rows[i].depth >= depth {
        if rows[i].depth == depth {
            set_size += 1;
            position += usize::from(i <= at);
        }
        i += 1;
    }
    Place {
        parent,
        position,
        set_size,
    }
}

/// The depths that leave each row outside the item's block under its parent. There are none where
/// the row below is deeper than the maximum depth lets the item go.
struct DepthRange {
    min: usize,
    max: usize,
    free: usize,
}

impl DepthRange {
    fn between(above: Option<usize>, below: Option<usize>, deepest: Option<usize>) -> Self {
        let free = above.map_or(0, |d| d + 1);
        let max = deepest.map_or(free, |d| d.min(free));
        let min = below.unwrap_or(0);
        DepthRange { min, max, free }
    }

    fn fit(&self, depth: i64) -> Option<usize> {
        let (min, max) = (self.min as i64, self.max as i64);
        (min <= max).then(|| depth.clamp(min, max) as usize)
    }

    fn max_depth_stops(&self, depth: i64) -> bool {
        self.max < self.free && depth > self.max as i64
    }
}

fn block_deepest(p: &TreeReorderPattern, rows: &[Line], block: &[usize]) -> Option<usize> {
    let in_block = || rows.iter().filter(|l| block.contains(&l.item));
    let head = in_block().next().map_or(0, |l| l.depth);
    let height = in_block().map(|l| l.depth).max().unwrap_or(head) - head;
    p.max_depth.map(|m| m.saturating_sub(height))
}

fn moved_rows(
    rows: &[Line],
    item: usize,
    before: Option<usize>,
    depth: usize,
) -> Option<Vec<Line>> {
    let from = rows.iter().position(|l| l.item == item)?;
    let end = subtree_end(rows, from);
    let head = rows[from].depth;
    let block = rows[from..end].iter().map(|l| Line {
        item: l.item,
        depth: l.depth - head + depth,
    });
    let mut rest: Vec<Line> = rows[..from].iter().chain(&rows[end..]).cloned().collect();
    let at = match before {
        Some(before) => rest.iter().position(|l| l.item == before)?,
        None => rest.len(),
    };
    if depth == head && at == from {
        return None;
    }
    rest.splice(at..at, block);
    Some(rest)
}

impl Draft {
    fn item(&self) -> usize {
        self.block[0]
    }

    fn head(&self) -> usize {
        let item = self.item();
        (self.rows.iter().position(|l| l.item == item)).unwrap_or_default()
    }

    fn shown_outside_block(&self, p: &TreeReorderPattern) -> Vec<usize> {
        (0..self.rows.len())
            .filter(|&i| !self.block.contains(&self.rows[i].item))
            .filter(|&i| shows(p, &self.rows, i, &self.block))
            .collect()
    }

    fn slot(&self, p: &TreeReorderPattern) -> usize {
        let head = self.head();
        (self.shown_outside_block(p).into_iter())
            .filter(|&i| i < head)
            .count()
    }

    /// The depths open to the item at `slot`, and the row that would be below it.
    fn open_at(&self, p: &TreeReorderPattern, slot: usize) -> (DepthRange, Option<usize>) {
        let others = self.shown_outside_block(p);
        let above = slot.checked_sub(1).map(|i| self.rows[others[i]].depth);
        let below = others.get(slot).map(|&i| &self.rows[i]);
        let deepest = block_deepest(p, &self.rows, &self.block);
        let range = DepthRange::between(above, below.map(|l| l.depth), deepest);
        (range, below.map(|l| l.item))
    }

    fn place(&mut self, p: &TreeReorderPattern, slot: usize, depth: i64) -> Placed {
        let (range, before) = self.open_at(p, slot);
        let fitted = range.fit(depth);
        let rows = fitted.and_then(|depth| moved_rows(&self.rows, self.item(), before, depth));
        let placed = Placed {
            moved: rows.is_some(),
            limited: range.max_depth_stops(depth),
        };
        if let Some(rows) = rows {
            self.rows = rows;
        }
        placed
    }

    fn shift(&mut self, p: &TreeReorderPattern, motion: Motion) -> Placed {
        let slot = self.slot(p);
        let last = self.shown_outside_block(p).len();
        let open = |&to: &usize| self.open_at(p, to).0.fit(0).is_some();
        let depth = self.rows[self.head()].depth as i64;
        let aim = self.aimed_depth as i64;
        let (to, depth, aims) = match motion {
            Motion::Up => ((0..slot).rev().find(open), aim, false),
            Motion::Down => ((slot + 1..=last).find(open), aim, false),
            Motion::Home => (Some(0), aim, false),
            Motion::End => (Some(last), aim, false),
            Motion::In => (Some(slot), depth + 1, true),
            Motion::Out => (Some(slot), depth - 1, true),
        };
        let Some(to) = to else {
            return Placed::default();
        };
        let placed = self.place(p, to, depth);
        if placed.moved && aims {
            self.aimed_depth = self.rows[self.head()].depth;
        }
        placed
    }
}

fn shows(p: &TreeReorderPattern, rows: &[Line], at: usize, block: &[usize]) -> bool {
    let item = rows[at].item;
    if block.first() == Some(&item) {
        return true;
    }
    let mut depth = rows[at].depth;
    for i in (0..at).rev() {
        if rows[i].depth < depth {
            depth = rows[i].depth;
            if hides(p, block, rows[i].item, item) {
                return false;
            }
        }
    }
    true
}

fn hides(p: &TreeReorderPattern, block: &[usize], ancestor: usize, item: usize) -> bool {
    let reaches = !block.contains(&item) || block.contains(&ancestor);
    p.rows[ancestor].collapsed && reaches
}

struct Model<'p> {
    p: &'p TreeReorderPattern,
    app: Vec<Line>,
    draft: Option<Draft>,
    refusing: bool,
}

impl<'p> Model<'p> {
    fn rows(&self) -> (&[Line], &[usize]) {
        match &self.draft {
            Some(draft) => (&draft.rows, &draft.block),
            None => (&self.app, &[]),
        }
    }

    fn row(&self, item: usize) -> &'p ExpectedTreeReorderRow {
        &self.p.rows[item]
    }

    fn at(&self, item: usize) -> usize {
        (self.app.iter().position(|l| l.item == item)).unwrap_or_default()
    }

    fn words(&self, said: Said, item: usize) -> Option<String> {
        let rows = match (said, &self.draft) {
            (Said::Grab | Said::Back, _) | (_, None) => &self.app,
            (Said::Move | Said::Drop, Some(draft)) => &draft.rows,
        };
        let at = rows.iter().position(|l| l.item == item)?;
        let place = place_of(rows, at);
        let within = (place.parent)
            .map(|i| format!(" in {}", self.row(rows[i].item).name))
            .unwrap_or_default();
        let place = format!(
            "level {}{within}, position {} of {}",
            rows[at].depth + 1,
            place.position,
            place.set_size
        );
        let name = &self.row(item).name;
        Some(match said {
            Said::Grab => format!("Picked up {name}, {place}."),
            Said::Move => format!("{name}, {place}."),
            Said::Drop => format!("Dropped {name} at {place}."),
            Said::Back => format!("Moved {name} back to {place}."),
        })
    }

    fn lift(&mut self, item: usize) -> Option<String> {
        let at = self.at(item);
        let block = self.app[at..subtree_end(&self.app, at)]
            .iter()
            .map(|l| l.item)
            .collect();
        self.draft = Some(Draft {
            block,
            rows: self.app.clone(),
            aimed_depth: self.app[at].depth,
        });
        self.words(Said::Grab, item)
    }

    fn shift(&mut self, motion: Motion) -> Placed {
        let p = self.p;
        (self.draft.as_mut()).map_or_else(Placed::default, |draft| draft.shift(p, motion))
    }

    fn land(&mut self) -> Option<String> {
        let draft = self.draft.clone()?;
        let item = draft.item();
        if draft.rows == self.app {
            let heard = self.words(Said::Drop, item);
            self.draft = None;
            return heard;
        }
        if self.refusing {
            self.draft = None;
            return self.words(Said::Back, item);
        }
        let heard = self.words(Said::Drop, item);
        self.app = draft.rows;
        self.draft = None;
        heard
    }

    fn put_back(&mut self) -> Option<String> {
        let item = self.draft.take()?.item();
        self.words(Said::Back, item)
    }

    fn follow(&mut self, at: (f32, f32), grip: (f32, f32), middles: &[f32]) {
        let slot = middles.iter().filter(|&&m| m < at.1).count();
        let sideways = match self.p.rtl {
            true => grip.0 - at.0,
            false => at.0 - grip.0,
        };
        let levels = (f64::from(sideways) / f64::from(self.p.indent) + 0.5).floor() as i64;
        let p = self.p;
        if let Some(draft) = &mut self.draft {
            let depth = draft.aimed_depth as i64 + levels;
            draft.place(p, slot, depth);
        }
    }

    fn drag_heard(&self, moved: bool, item: usize, picked: bool) -> Option<String> {
        match (moved, picked) {
            (true, _) => self.words(Said::Move, item),
            (false, true) => self.words(Said::Grab, item),
            (false, false) => None,
        }
    }

    fn slot_beside_and_into(&self) -> Option<usize> {
        let draft = self.draft.as_ref()?;
        let others = draft.shown_outside_block(self.p);
        let aim = draft.aimed_depth;
        (1..=others.len()).find(|&to| {
            let mut into = draft.clone();
            let mut beside = draft.clone();
            into.place(self.p, to, aim as i64 + 1);
            beside.place(self.p, to, aim as i64);
            let depth = |d: &Draft| d.rows[d.head()].depth;
            depth(&into) == aim + 1 && depth(&beside) == aim && to != draft.slot(self.p)
        })
    }
}

struct Focus {
    key: String,
    ring: bool,
}

struct Check<'a, 'p, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'p TreeReorderPattern,
    model: Model<'p>,
    focus: Option<Focus>,
    heard: String,
}

impl<'a, 'p, S: 'static> Check<'a, 'p, S> {
    fn new(rt: &'a mut Runtime<S>, p: &'p TreeReorderPattern) -> Result<Self, PatternError> {
        let mut run = PatternRun::new(rt);
        let mut names: Vec<_> = p.rows.iter().map(|r| &r.name).collect();
        names.sort();
        names.dedup();
        run.check("fixture: unique row names", p.rows.len(), names.len())?;
        let app: Vec<Line> = (p.rows.iter().enumerate())
            .map(|(item, r)| Line {
                item,
                depth: r.depth,
            })
            .collect();
        let nests = (app.first().is_some_and(|l| l.depth == 0))
            && app.windows(2).all(|w| w[1].depth <= w[0].depth + 1);
        run.check("fixture: rows nest from depth 0", true, nests)?;
        let first = app.len() > 2
            && p.rows[0].enabled
            && subtree_end(&app, 0) == 1
            && subtree_end(&app, 1) > 2
            && !p.rows[1].collapsed
            && p.rows[p.rows.len() - 1].enabled;
        run.check(
            "fixture: an enabled first row with no rows under it, an open branch after it, \
             an enabled last row",
            true,
            first,
        )?;
        let tree = run.settle("start")?;
        let heard = said(&tree);
        Ok(Check {
            run,
            p,
            model: Model {
                p,
                app,
                draft: None,
                refusing: false,
            },
            focus: None,
            heard,
        })
    }

    fn row(&self, item: usize) -> &'p ExpectedTreeReorderRow {
        &self.p.rows[item]
    }

    fn focus_on(&mut self, key: &str, ring: bool) {
        self.focus = Some(Focus {
            key: key.to_owned(),
            ring,
        });
    }

    fn expect(&mut self, step: &str, heard: Option<String>) -> Result<(), PatternError> {
        let tree = self.run.settle(step)?;
        self.rows_a_reader_meets(step, &tree)?;
        self.outline(step, &tree)?;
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

    fn rows_a_reader_meets(&mut self, step: &str, tree: &Value) -> Result<(), PatternError> {
        let node = self.run.keyed(step, tree, &self.p.tree_key)?;
        let role = node["role"].as_str().unwrap_or_default();
        self.run
            .check(&format!("{step}: the tree's role"), TREE, role)?;
        let name = node["name"].as_str().unwrap_or_default();
        self.run.check(
            &format!("{step}: the tree's name"),
            self.p.name.as_str(),
            name,
        )?;
        let items = all(node, |n| n["role"] == TREE_ITEM);
        let children = (node["children"].as_array().into_iter().flatten())
            .filter(|n| n["role"] == TREE_ITEM)
            .count();
        self.run.check(
            &format!("{step}: every tree item a child of the tree"),
            items.len(),
            children,
        )?;
        type Read<'v> = (
            &'v str,
            &'v str,
            Option<u64>,
            Option<u64>,
            Option<u64>,
            (bool, bool),
        );
        let read: Vec<Read<'_>> = (items.iter())
            .map(|item| {
                let st = states(item);
                (
                    item["key"].as_str().unwrap_or_default(),
                    item["name"].as_str().unwrap_or_default(),
                    item["level"].as_u64(),
                    item["position"].as_u64(),
                    item["setSize"].as_u64(),
                    (st.contains(&"expanded"), st.contains(&"collapsed")),
                )
            })
            .collect();
        let (rows, block) = self.model.rows();
        let (rows, block) = (rows.to_vec(), block.to_vec());
        let shown: Vec<usize> = (0..rows.len())
            .filter(|&i| shows(self.p, &rows, i, &block))
            .collect();
        let expected: Vec<Read<'_>> = (shown.iter())
            .map(|&i| {
                let row = self.row(rows[i].item);
                let place = place_of(&rows, i);
                let parent = subtree_end(&rows, i) > i + 1;
                let open = parent && !row.collapsed;
                (
                    row.key.as_str(),
                    row.name.as_str(),
                    Some(rows[i].depth as u64 + 1),
                    Some(place.position as u64),
                    Some(place.set_size as u64),
                    (open, parent && !open),
                )
            })
            .collect();
        self.run.check(
            &format!(
                "{step}: the rows that show, with their level, place, set size and expanded state"
            ),
            expected,
            read,
        )?;
        for (&i, node) in shown.iter().zip(&items) {
            let row = self.row(rows[i].item);
            let handles = all(node, |h| h["key"] == row.handle_key.as_str());
            self.run.check(
                &format!("{step}: {}'s handle inside it", row.name),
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
                &format!("{step}: {}'s handle, disabled and taking a click", row.name),
                (BUTTON, row.handle_name.as_str(), !row.enabled, row.enabled),
                read,
            )?;
        }
        Ok(())
    }

    fn outline(&mut self, step: &str, tree: &Value) -> Result<(), PatternError> {
        let node = self.run.keyed(step, tree, &self.p.outline_key)?;
        let read = node["name"].as_str().unwrap_or_default().to_owned();
        let lines: Vec<String> = (self.model.app.iter())
            .map(|l| format!("{}{}", "  ".repeat(l.depth), self.row(l.item).name))
            .collect();
        self.run.check(
            &format!("{step}: the rows the app holds"),
            lines.join("\n"),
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

    fn focus_handle(&mut self, step: &str, item: usize) -> Result<(), PatternError> {
        let key = self.row(item).handle_key.clone();
        self.run.focus(step, &key)?;
        self.focus_on(&key, true);
        self.expect(step, None)
    }

    fn pick(&mut self, step: &str, item: usize, key: Key) -> Result<(), PatternError> {
        let heard = self.model.lift(item);
        self.key(step, key, heard)
    }

    fn arrow(&self, motion: Motion) -> Key {
        match (motion, self.p.rtl) {
            (Motion::Up, _) => Key::Up,
            (Motion::Down, _) => Key::Down,
            (Motion::Home, _) => Key::Home,
            (Motion::End, _) => Key::End,
            (Motion::In, false) | (Motion::Out, true) => Key::Right,
            (Motion::In, true) | (Motion::Out, false) => Key::Left,
        }
    }

    fn step(&mut self, step: &str, motion: Motion) -> Result<Placed, PatternError> {
        let placed = self.model.shift(motion);
        let item = self.model.draft.as_ref().map(Draft::item);
        let heard = item.filter(|_| placed.moved);
        let heard = heard.and_then(|item| self.model.words(Said::Move, item));
        let key = self.arrow(motion);
        self.key(step, key, heard)?;
        Ok(placed)
    }

    fn drop_with(&mut self, step: &str, key: Key) -> Result<(), PatternError> {
        let heard = self.model.land();
        self.key(step, key, heard)
    }

    fn tab_order(&mut self) -> Result<(), PatternError> {
        let before = self.p.before_key.clone();
        self.run
            .focus("focus the control before the tree", &before)?;
        self.focus_on(&before, true);
        self.expect("focus the control before the tree", None)?;
        let app = &self.model.app;
        let shown: Vec<usize> = (0..app.len())
            .filter(|&i| shows(self.p, app, i, &[]))
            .map(|i| app[i].item)
            .collect();
        for &item in &shown {
            let step = format!("Tab onto {}'s handle", self.row(item).name);
            self.focus_on(&self.row(item).handle_key.clone(), true);
            self.key(&step, Key::Tab, None)?;
        }
        let after = self.p.after_key.clone();
        self.focus_on(&after, true);
        self.key("Tab past the last handle", Key::Tab, None)?;
        let shift = Mods {
            shift: true,
            ..PLAIN
        };
        for &item in shown.iter().rev() {
            let step = format!("Shift-Tab back onto {}'s handle", self.row(item).name);
            self.focus_on(&self.row(item).handle_key.clone(), true);
            self.key_with(&step, Key::Tab, shift, None)?;
        }
        Ok(())
    }

    fn keyboard(&mut self) -> Result<(), PatternError> {
        self.focus_handle("focus the first handle", 0)?;
        self.pick("Space picks the first row up", 0, Key::Text(" ".into()))?;
        self.step("the arrow in a level at the top moves nothing", Motion::In)?;
        let primary = Mods { cmd: true, ..PLAIN };
        self.key_with("⌘ with Down moves nothing", Key::Down, primary, None)?;
        self.step("Down takes it into the branch below", Motion::Down)?;
        let entered = self.model.draft.as_ref().map(|d| d.rows[d.head()].depth);
        self.run.check(
            "fixture: Down takes the first row into the branch after it",
            Some(1),
            entered,
        )?;
        self.step("Down again", Motion::Down)?;
        self.step("Down past the branch's last row", Motion::Down)?;
        let inward = self.step("the arrow in a level", Motion::In)?;
        let outward = self.step("the arrow out a level", Motion::Out)?;
        self.run.check(
            "fixture: three Downs take the first row where the arrows move it in and out",
            (true, true),
            (inward.moved, outward.moved),
        )?;
        self.drop_with("Space drops it", Key::Text(" ".into()))
    }

    fn escape(&mut self) -> Result<(), PatternError> {
        self.pick("Space picks it up again", 0, Key::Text(" ".into()))?;
        self.step("Down moves it on", Motion::Down)?;
        let heard = self.model.put_back();
        self.key("Escape puts it back", Key::Escape, heard)
    }

    fn home_and_end(&mut self) -> Result<(), PatternError> {
        self.pick("Enter picks it up", 0, Key::Enter)?;
        self.step("Home moves it first", Motion::Home)?;
        self.step("Up at the start moves nothing", Motion::Up)?;
        self.step("End moves it last", Motion::End)?;
        self.step("Down at the end moves nothing", Motion::Down)?;
        self.drop_with("Enter drops it", Key::Enter)
    }

    fn tab_out(&mut self) -> Result<(), PatternError> {
        self.pick("Space picks it up", 0, Key::Text(" ".into()))?;
        self.step("Home moves it first", Motion::Home)?;
        self.step("End moves it last", Motion::End)?;
        let heard = self.model.put_back();
        let after = self.p.after_key.clone();
        self.focus_on(&after, true);
        self.key("Tab puts it back and moves on", Key::Tab, heard)
    }

    fn focus_elsewhere(&mut self) -> Result<(), PatternError> {
        self.focus_handle("focus the first handle", 0)?;
        self.pick("Space picks it up", 0, Key::Text(" ".into()))?;
        self.step("End moves it last", Motion::End)?;
        let heard = self.model.put_back();
        let before = self.p.before_key.clone();
        let step = "focus on another control puts it back and stays there";
        self.run.focus_at_once(step, &before)?;
        self.focus_on(&before, true);
        self.expect(step, heard)
    }

    fn collapsed(&mut self) -> Result<(), PatternError> {
        let app = &self.model.app;
        let found = (1..app.len()).find(|&i| {
            self.row(app[i].item).collapsed
                && subtree_end(app, i) > i + 1
                && shows(self.p, app, i, &[])
        });
        self.run
            .check("fixture: a collapsed row that shows", true, found.is_some())?;
        let branch = self.model.app[found.unwrap_or_default()].item;
        self.focus_handle("focus the first handle", 0)?;
        self.pick("Space picks the first row up", 0, Key::Text(" ".into()))?;
        for _ in 0..self.model.app.len() {
            let Some(draft) = &self.model.draft else {
                break;
            };
            let others = draft.shown_outside_block(self.p);
            let target = others
                .iter()
                .position(|&i| draft.rows[i].item == branch)
                .map_or(0, |at| at + 1);
            let slot = draft.slot(self.p);
            match slot.cmp(&target) {
                std::cmp::Ordering::Less => {
                    self.step("Down toward the collapsed row", Motion::Down)?
                }
                std::cmp::Ordering::Greater => {
                    self.step("Up toward the collapsed row", Motion::Up)?
                }
                std::cmp::Ordering::Equal => break,
            };
        }
        self.step(
            "the arrow in a level takes it into the collapsed row",
            Motion::In,
        )?;
        let parent = (self.model.draft.as_ref())
            .and_then(|d| place_of(&d.rows, d.head()).parent.map(|i| d.rows[i].item));
        self.run.check(
            "fixture: the first row goes into the collapsed row, after its children",
            Some(branch),
            parent,
        )?;
        let heard = self.model.put_back();
        self.key("Escape puts it back", Key::Escape, heard)
    }

    fn max_depth(&mut self) -> Result<(), PatternError> {
        if self.p.max_depth.is_none() {
            return Ok(());
        }
        let last = self.p.rows.len() - 1;
        self.focus_handle("focus the last handle", last)?;
        self.pick("Space picks the last row up", last, Key::Text(" ".into()))?;
        let mut limited = false;
        for _ in 0..=self.model.app.len() {
            let placed = self.step("the arrow in a level", Motion::In)?;
            if !placed.moved {
                limited = placed.limited;
                break;
            }
        }
        self.run
            .check("fixture: the maximum depth stops a move in", true, limited)?;
        let heard = self.model.put_back();
        self.key("Escape puts it back", Key::Escape, heard)
    }

    fn past_a_closed_place(&mut self) -> Result<(), PatternError> {
        let app = &self.model.app;
        let walks: Vec<(usize, Motion)> = (0..app.len())
            .filter(|&at| self.row(app[at].item).enabled && shows(self.p, app, at, &[]))
            .flat_map(|at| [(app[at].item, Motion::Up), (app[at].item, Motion::Down)])
            .collect();
        let found = walks.into_iter().find_map(|(item, motion)| {
            self.model.lift(item);
            let mut draft = self.model.draft.take()?;
            let steps = (1..=self.p.rows.len()).find(|_| {
                let from = draft.slot(self.p);
                draft.shift(self.p, motion);
                draft.slot(self.p).abs_diff(from) > 1
            })?;
            Some((item, motion, steps))
        });
        let Some((item, motion, steps)) = found else {
            return Ok(());
        };
        self.focus_handle("focus a handle whose row the maximum depth keeps out", item)?;
        self.pick("Space picks that row up", item, Key::Text(" ".into()))?;
        for _ in 0..steps {
            self.step("the arrow steps it past a place too deep for it", motion)?;
        }
        let heard = self.model.put_back();
        self.key("Escape puts it back", Key::Escape, heard)
    }

    fn refused(&mut self) -> Result<(), PatternError> {
        let refuse = self.p.refuse_key.clone();
        self.ax_click("turn the app's refusal on", &refuse, None)?;
        self.model.refusing = true;
        self.focus_handle("focus a handle to refuse its drop", 0)?;
        self.pick("Space picks it up", 0, Key::Text(" ".into()))?;
        let mut down = self.model.draft.clone();
        let down = down.as_mut().map(|d| d.shift(self.p, Motion::Down));
        let motion = match down.is_some_and(|placed| placed.moved) {
            true => Motion::Down,
            false => Motion::Up,
        };
        let placed = self.step("an arrow moves it", motion)?;
        self.run.check(
            "fixture: Down or Up moves the first row",
            true,
            placed.moved,
        )?;
        self.drop_with(
            "Space drops it, and the app's refusal puts it back",
            Key::Text(" ".into()),
        )?;
        self.model.refusing = false;
        self.ax_click("turn the app's refusal off", &refuse, None)
    }

    fn assistive_click(&mut self) -> Result<(), PatternError> {
        let handle = self.row(0).handle_key.clone();
        let before = self.p.before_key.clone();
        self.run
            .focus("focus the control before the tree", &before)?;
        self.focus_on(&before, true);
        self.expect("focus the control before the tree", None)?;
        let heard = self.model.lift(0);
        self.focus_on(&handle, true);
        self.ax_click(
            "an assistive Click on the handle picks its row up",
            &handle,
            heard,
        )?;
        let heard = self.model.land();
        self.ax_click("another drops it", &handle, heard)
    }

    fn disabled(&mut self) -> Result<(), PatternError> {
        let app = &self.model.app;
        let found =
            (0..app.len()).find(|&i| !self.row(app[i].item).enabled && shows(self.p, app, i, &[]));
        self.run
            .check("fixture: a disabled row that shows", true, found.is_some())?;
        let at = found.unwrap_or_default();
        let item = self.model.app[at].item;
        self.focus_handle("focus a disabled row's handle", item)?;
        self.key("Space on it picks nothing up", Key::Text(" ".into()), None)?;
        self.key("Down then moves nothing", Key::Down, None)?;
        let grip = self.grip("press the disabled row", item)?;
        self.press("press the disabled row", grip, item)?;
        let to = (
            grip.0,
            grip.1 + self.rect("drag it", &self.row(item).key.clone())?[3],
        );
        self.pointer_to(to);
        self.expect("a drag of it moves nothing", None)?;
        self.no_copy("a drag of it moves nothing")?;
        self.run.rt.pointer_up(to.0, to.1);
        self.run.rt.frame(FRAME);
        self.expect("its release drops nothing", None)?;
        let app = &self.model.app;
        let neighbour = (0..app.len())
            .filter(|&i| i != at && self.row(app[i].item).enabled)
            .filter(|&i| shows(self.p, app, i, &[]))
            .filter(|&i| !(i < at && subtree_end(app, i) > at))
            .min_by_key(|&i| i.abs_diff(at));
        let Some(from) = neighbour else {
            return Ok(());
        };
        let other = self.model.app[from].item;
        let (motion, toward) = match from < at {
            true => (Motion::Down, "Down"),
            false => (Motion::Up, "Up"),
        };
        self.focus_handle("focus a handle near the disabled row", other)?;
        self.pick("Space picks that row up", other, Key::Text(" ".into()))?;
        for _ in 0..=self.model.app.len() {
            let draft = self.model.draft.as_ref();
            let head = draft.map_or(0, |d| d.head());
            let past = draft.is_some_and(|d| match motion {
                Motion::Down => d.rows[..head].iter().any(|l| l.item == item),
                _ => d.rows[head..].iter().any(|l| l.item == item),
            });
            if past {
                break;
            }
            self.step(&format!("{toward} moves it past the disabled row"), motion)?;
        }
        self.drop_with("Space drops it there", Key::Text(" ".into()))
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

    fn grip(&mut self, step: &str, item: usize) -> Result<(f32, f32), PatternError> {
        let key = self.row(item).handle_key.clone();
        let [x, y, w, h] = self.rect(step, &key)?;
        Ok((x + w / 2.0, y + h / 2.0))
    }

    fn press(&mut self, step: &str, at: (f32, f32), item: usize) -> Result<(), PatternError> {
        self.run.rt.pointer_move(at.0, at.1);
        self.run.rt.pointer_down(at.0, at.1);
        self.run.rt.frame(FRAME);
        let handle = self.row(item).handle_key.clone();
        self.focus_on(&handle, false);
        self.expect(step, None)
    }

    fn pointer_to(&mut self, at: (f32, f32)) {
        self.run.rt.pointer_move(at.0, at.1);
        self.run.rt.frame(FRAME);
    }

    fn no_copy(&mut self, step: &str) -> Result<(), PatternError> {
        let key = self.p.preview_key.clone();
        let drawn = (self.run.rt.elements().into_iter())
            .filter(|e| e.key.as_deref() == Some(key.as_str()) && !e.exiting)
            .count();
        self.run.check(&format!("{step}: no copy drawn"), 0, drawn)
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
            &format!("{step}: the copy at the row's place moved by the pointer's travel"),
            expected,
            drawn.map(half),
        )
    }

    fn middles_outside_block(&mut self, step: &str) -> Result<Vec<f32>, PatternError> {
        let Some(draft) = self.model.draft.clone() else {
            return Ok(Vec::new());
        };
        let mut middles = Vec::new();
        for i in draft.shown_outside_block(self.p) {
            let key = self.row(draft.rows[i].item).key.clone();
            let [_, y, _, h] = self.rect(step, &key)?;
            middles.push(y + h / 2.0);
        }
        Ok(middles)
    }

    fn drag(&mut self) -> Result<(), PatternError> {
        let start = self.rect("the row to drag", &self.row(0).key.clone())?;
        let grip = self.grip("press the first row's handle", 0)?;
        self.press("press the first row's handle", grip, 0)?;
        self.no_copy("press the first row's handle")?;
        self.pointer_to((grip.0, grip.1 + 2.0));
        self.expect("a 2-point move drags nothing", None)?;
        self.no_copy("a 2-point move drags nothing")?;
        self.model.lift(0);
        let to = self.model.slot_beside_and_into();
        self.run.check(
            "fixture: a place where the first row goes beside a row and into it",
            true,
            to.is_some(),
        )?;
        let to = to.unwrap_or_default();
        let middles = self.middles_outside_block("drag into a row")?;
        let inward = match self.p.rtl {
            true => -self.p.indent,
            false => self.p.indent,
        };
        let at = (grip.0 + inward, middles[to - 1] + 1.0);
        let before = self.model.draft.clone().map(|d| d.rows);
        self.model.follow(at, grip, &middles);
        let moved = self.model.draft.as_ref().map(|d| d.rows.clone()) != before;
        self.pointer_to(at);
        let heard = self.model.drag_heard(moved, 0, true);
        self.expect("drag past a row's middle and a level in", heard)?;
        let travel = (at.0 - grip.0, at.1 - grip.1);
        self.copy_follows("drag past a row's middle and a level in", start, travel)?;
        let middles = self.middles_outside_block("drag back a level")?;
        let slot = self.model.draft.as_ref().map_or(0, |d| d.slot(self.p));
        let at = (grip.0, middles[slot - 1] + 1.0);
        let before = self.model.draft.clone().map(|d| d.rows);
        self.model.follow(at, grip, &middles);
        let moved = self.model.draft.as_ref().map(|d| d.rows.clone()) != before;
        self.run
            .check("fixture: the drag back a level moves it", true, moved)?;
        self.pointer_to(at);
        let heard = self.model.drag_heard(moved, 0, false);
        self.expect("drag back a level, beside the row", heard)?;
        self.run.rt.pointer_up(at.0, at.1);
        self.run.rt.frame(FRAME);
        let heard = self.model.land();
        self.expect("release it there", heard)?;
        self.no_copy("release it there")
    }

    fn drag_cancelled(&mut self) -> Result<(), PatternError> {
        for cancel in ["Escape", "a window blur"] {
            let grip = self.grip("press the first row's handle again", 0)?;
            self.press("press the first row's handle again", grip, 0)?;
            self.model.lift(0);
            let middles = self.middles_outside_block("drag past the row after it")?;
            let slot = self.model.draft.as_ref().map_or(0, |d| d.slot(self.p));
            let below = middles.get(slot).copied();
            self.run
                .check("fixture: a row after the first row", true, below.is_some())?;
            let at = (grip.0, below.unwrap_or_default() + 1.0);
            let before = self.model.draft.clone().map(|d| d.rows);
            self.model.follow(at, grip, &middles);
            let moved = self.model.draft.as_ref().map(|d| d.rows.clone()) != before;
            self.pointer_to(at);
            let heard = self.model.drag_heard(moved, 0, true);
            self.expect("drag past the row after it", heard)?;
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
            let heard = self.model.put_back();
            self.expect(&step, heard)?;
            self.no_copy(&step)?;
            self.run.rt.pointer_up(at.0, at.1);
            self.run.rt.frame(FRAME);
            self.expect(&format!("the release after {cancel}"), None)?;
        }
        Ok(())
    }

    fn click(&mut self) -> Result<(), PatternError> {
        let grip = self.grip("click a handle", 0)?;
        self.press("press it without moving", grip, 0)?;
        self.run.rt.pointer_up(grip.0, grip.1);
        self.run.rt.frame(FRAME);
        self.expect("release it where it went down", None)?;
        self.press("press it again", grip, 0)?;
        let nudge = (grip.0, grip.1 + 2.0);
        self.pointer_to(nudge);
        self.expect("move it 2 points", None)?;
        self.run.rt.pointer_up(nudge.0, nudge.1);
        self.run.rt.frame(FRAME);
        self.expect("release it 2 points from where it went down", None)
    }
}
