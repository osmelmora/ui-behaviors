use rune::rune_a11y::Action as Ak;
use rune::rune_json::Value;
use rune::{Key, Runtime};

use super::overlay::{PLAIN, PatternRun, SHIFT};
use super::{FRAME, PatternError, PatternReport, actions, all, bounds, states};

const NAVIGATION: &str = "navigation";
const LIST: &str = "list";
const LIST_ITEM: &str = "list-item";
const BUTTON: &str = "button";

/// A pagination of buttons between two focusable sentinels, by the APG's landmark and
/// `aria-current` guidance and vercel's pagination. Links aren't covered: a press on one leaves
/// the app to its route.
///
/// The fixture starts on the first of its `lists`, with nothing disabled as a whole, and draws
/// every page and gap at one width. Its `lists` must be in reach of each other by presses, each
/// leading nearer, after one press on First or Last where none does. Every control has a key.
/// Expected values come from here and the pattern's rules, never from `ui-behaviors`.
#[derive(Clone, Debug)]
pub struct PaginationPattern {
    /// The `navigation` landmark.
    pub pagination_key: String,
    /// The landmark's accessible name, not empty.
    pub name: String,
    /// The accessible name of every page, from the first to the last. No two controls share one.
    pub pages: Vec<String>,
    /// The name of the step to the first page, `None` without one.
    pub first: Option<String>,
    /// The name of the step to the page before, `None` without one.
    pub previous: Option<String>,
    /// The name of the step to the page after, `None` without one.
    pub next: Option<String>,
    /// The name of the step to the last page, `None` without one.
    pub last: Option<String>,
    /// What the list holds on a few pages. Every control there is pressed in every way.
    pub lists: Vec<ExpectedPageList>,
    /// The focusable control just before the pagination in tree order.
    pub before_key: String,
    /// The focusable control just after the pagination in tree order.
    pub after_key: String,
    /// Named by how many times the app was told of a new page.
    pub changes_key: String,
    /// The window's default button, named by its press count.
    pub default_button_key: String,
}

/// What a pagination lists while the app shows one page. Pages count from 1.
#[derive(Clone, Debug)]
pub struct ExpectedPageList {
    /// The page the app shows.
    pub page: usize,
    /// The pages the list holds, in order, without its gaps.
    pub shown: Vec<usize>,
}

/// A button of the list: a page or a step.
#[derive(Clone, Debug, PartialEq)]
struct Control {
    name: String,
    /// The page it leads to, `None` for a step at the end it goes to.
    to: Option<usize>,
    current: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Press {
    Enter,
    Space,
    Pointer,
    AssistiveClick,
}

const PRESSES: [Press; 4] = [
    Press::Enter,
    Press::Space,
    Press::Pointer,
    Press::AssistiveClick,
];

pub(super) fn check<S: 'static>(
    rt: &mut Runtime<S>,
    p: &PaginationPattern,
) -> Result<PatternReport, PatternError> {
    let mut c = PaginationCheck::new(rt, p)?;
    for list in &p.lists {
        c.go_to(list.page)?;
        c.tab_stops_at_every_control()?;
        for control in c.controls.clone() {
            for press in PRESSES {
                c.go_to(list.page)?;
                c.press(press, &control)?;
            }
        }
    }
    c.run.report.result()
}

struct PaginationCheck<'a, 'p, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'p PaginationPattern,
    page: usize,
    changes: u64,
    /// The list's controls on `page`, in order.
    controls: Vec<Control>,
    /// Where the list and the steps lie on every page.
    places: Vec<[f32; 4]>,
}

impl<'a, 'p, S: 'static> PaginationCheck<'a, 'p, S> {
    fn new(rt: &'a mut Runtime<S>, p: &'p PaginationPattern) -> Result<Self, PatternError> {
        let mut run = PatternRun::new(rt);
        run.check("fixture: the landmark has a name", false, p.name.is_empty())?;
        let steps = [&p.first, &p.previous, &p.next, &p.last];
        let names = || steps.into_iter().flatten().chain(&p.pages);
        let mut unique: Vec<_> = names().collect();
        unique.sort();
        unique.dedup();
        run.check("fixture: unique names", names().count(), unique.len())?;
        let described = p.lists.iter().all(|list| list.shown.contains(&list.page));
        run.check("fixture: each list holds its page", true, described)?;
        let start = p.lists.first().map(|list| list.page);
        run.check("fixture: a list", true, start.is_some())?;
        let tree = run.settle("start")?;
        let changes = run.presses("start", &tree, &p.changes_key)?;
        let mut c = PaginationCheck {
            run,
            p,
            page: start.unwrap_or(1),
            changes,
            controls: Vec::new(),
            places: Vec::new(),
        };
        c.places = c.read_places("start", &tree)?;
        c.expect("start", &tree)?;
        Ok(c)
    }

    /// The steps before the pages, then those after, each with where it leads from `self.page`.
    fn steps(&self) -> [Vec<Control>; 2] {
        let (p, page, last) = (self.p, self.page, self.p.pages.len());
        let back = |to| (page > 1).then_some(to);
        let on = |to| (page < last).then_some(to);
        let step = |(name, to): (&Option<String>, Option<usize>)| {
            name.clone().map(|name| Control {
                name,
                to,
                current: false,
            })
        };
        [
            [(&p.first, back(1)), (&p.previous, back(page.max(2) - 1))],
            [(&p.next, on(page + 1)), (&p.last, on(last))],
        ]
        .map(|side| side.into_iter().filter_map(step).collect())
    }

    /// The pages the list holds: those the fixture describes for `self.page`, else those read,
    /// held to the rules of any page list.
    fn shown(&mut self, step: &str, read: &[&str]) -> Result<Vec<usize>, PatternError> {
        let described = self.p.lists.iter().find(|list| list.page == self.page);
        if let Some(list) = described {
            return Ok(list.shown.clone());
        }
        let number = |name: &&str| self.p.pages.iter().position(|page| page == name);
        let shown: Vec<_> = read.iter().filter_map(number).map(|at| at + 1).collect();
        self.run.check(
            &format!("{step}: the list holds the current page"),
            true,
            shown.contains(&self.page),
        )?;
        self.run.check(
            &format!("{step}: pages in order, and no gap where one page is left out"),
            true,
            shown
                .windows(2)
                .all(|pair| pair[0] < pair[1] && pair[1] - pair[0] != 2),
        )?;
        Ok(shown)
    }

    fn read_places(&mut self, step: &str, tree: &Value) -> Result<Vec<[f32; 4]>, PatternError> {
        let landmark = self.run.keyed(step, tree, &self.p.pagination_key)?;
        let steps = self.steps().concat();
        let placed = all(landmark, |n| {
            n["role"] == LIST || steps.iter().any(|step| n["name"] == *step.name)
        });
        Ok(placed.into_iter().map(bounds).collect())
    }

    fn expect(&mut self, step: &str, tree: &Value) -> Result<(), PatternError> {
        let p = self.p;
        let landmark = self.run.keyed(step, tree, &p.pagination_key)?;
        self.run.check(
            &format!("{step}: the landmark's role and name"),
            (Some(NAVIGATION), Some(p.name.as_str())),
            (landmark["role"].as_str(), landmark["name"].as_str()),
        )?;
        let lists = all(landmark, |n| n["role"] == LIST);
        self.run
            .check(&format!("{step}: one list"), 1, lists.len())?;
        let items = lists[0]["children"].as_array().into_iter().flatten();
        let buttons_to_an_item: Vec<_> = items
            .map(|item| (item["role"].as_str(), all(item, |n| n["role"] == BUTTON)))
            .collect();
        self.run.check(
            &format!("{step}: each item of the list is a list item with one button"),
            vec![(Some(LIST_ITEM), 1); buttons_to_an_item.len()],
            buttons_to_an_item
                .iter()
                .map(|(role, buttons)| (*role, buttons.len()))
                .collect(),
        )?;
        let buttons: Vec<&Value> = buttons_to_an_item
            .into_iter()
            .flat_map(|(_, b)| b)
            .collect();
        let read: Vec<_> = buttons.iter().filter_map(|b| b["name"].as_str()).collect();
        let pages = self.shown(step, &read)?.into_iter().map(|page| Control {
            name: p.pages[page - 1].clone(),
            to: Some(page),
            current: page == self.page,
        });
        let [before, after] = self.steps();
        let controls: Vec<_> = before.into_iter().chain(pages).chain(after).collect();
        self.run.check(
            &format!("{step}: the buttons (name, current page, disabled, offers a click)"),
            controls
                .iter()
                .map(|c| (c.name.as_str(), c.current, c.to.is_none(), c.to.is_some()))
                .collect::<Vec<_>>(),
            buttons
                .iter()
                .map(|b| {
                    (
                        b["name"].as_str().unwrap_or_default(),
                        b["current"] == "page",
                        states(b).contains(&"disabled"),
                        actions(b).contains(&"click"),
                    )
                })
                .collect(),
        )?;
        self.run.check(
            &format!("{step}: one node in the landmark reads as the current page"),
            1,
            all(landmark, |n| n["current"] == "page").len(),
        )?;
        let named = |n: &Value| n["name"].as_str().is_some_and(|name| !name.is_empty());
        let in_buttons: usize = buttons.iter().map(|b| all(b, named).len()).sum();
        self.run.check(
            &format!("{step}: nothing reads outside the buttons, such as a gap"),
            1 + in_buttons,
            all(landmark, named).len(),
        )?;
        let places = self.read_places(step, tree)?;
        self.run.check(
            &format!("{step}: the list and the steps lie where they did"),
            self.places.clone(),
            places,
        )?;
        self.controls = controls;
        let changes = self.run.presses(step, tree, &p.changes_key)?;
        self.run.check(
            &format!("{step}: times the app was told of a new page"),
            self.changes,
            changes,
        )?;
        let defaults = self.run.presses(step, tree, &p.default_button_key)?;
        self.run
            .check(&format!("{step}: default button presses"), 0, defaults)
    }

    fn key_of(&mut self, step: &str, name: &str) -> Result<String, PatternError> {
        let tree = self.run.settle(step)?;
        let landmark = self.run.keyed(step, &tree, &self.p.pagination_key)?;
        let found = all(landmark, |n| n["role"] == BUTTON && n["name"] == name);
        let keys: Vec<_> = found.iter().filter_map(|n| n["key"].as_str()).collect();
        self.run
            .check(&format!("{step}: one key for {name}"), 1, keys.len())?;
        Ok(keys[0].to_owned())
    }

    /// Presses the control that leads nearest to `page`, until the app shows it. Where nothing
    /// leads nearer, as with no Previous and no page shown before the current one, it goes to an
    /// end once, through First or Last, and on from there.
    fn go_to(&mut self, page: usize) -> Result<(), PatternError> {
        let ends = [1, self.p.pages.len()];
        let mut reset = false;
        while self.page != page {
            let away = |control: &Control| control.to.map(|to| to.abs_diff(page));
            let controls = self.controls.iter().filter(|c| away(c).is_some());
            let nearest = controls.min_by_key(|c| away(c)).cloned();
            let nearer = nearest.filter(|c| away(c) < Some(self.page.abs_diff(page)));
            let to_an_end = || {
                let steps = self.steps().concat().into_iter();
                steps
                    .filter(|c| c.to.is_some_and(|to| ends.contains(&to)))
                    .min_by_key(away)
            };
            let resets = nearer.is_none();
            let next = nearer.or_else(|| (!reset).then(to_an_end).flatten());
            self.run.check(
                &format!(
                    "fixture: a press that leads from page {} to {page}",
                    self.page
                ),
                true,
                next.is_some(),
            )?;
            if let Some(control) = next {
                reset |= resets;
                self.press(Press::Pointer, &control)?;
            }
        }
        Ok(())
    }

    fn tab_stops_at_every_control(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        let on = format!("page {}", self.page);
        let mut stops = vec![p.before_key.clone()];
        for control in self.controls.clone() {
            stops.push(self.key_of(&on, &control.name)?);
        }
        stops.push(p.after_key.clone());
        self.run
            .focus(&format!("{on}: focus before"), &p.before_key)?;
        for stop in &stops[1..] {
            let step = format!("{on}: Tab to {stop}");
            self.run.key(&step, Key::Tab, PLAIN)?;
            self.run.focused(&step, stop, true)?;
        }
        for stop in stops.iter().rev().skip(1) {
            let step = format!("{on}: Shift+Tab to {stop}");
            self.run.key(&step, Key::Tab, SHIFT)?;
            self.run.focused(&step, stop, true)?;
        }
        Ok(())
    }

    fn press(&mut self, press: Press, control: &Control) -> Result<(), PatternError> {
        let step = format!("page {}: {press:?} on {}", self.page, control.name);
        let key = self.key_of(&step, &control.name)?;
        let typed = match press {
            Press::Enter => Some(Key::Enter),
            Press::Space => Some(Key::Text(" ".into())),
            Press::Pointer | Press::AssistiveClick => None,
        };
        let tree = match typed {
            Some(typed) => {
                self.run.focus(&step, &key)?;
                self.run.key(&step, typed.clone(), PLAIN)?;
                self.run.key_up(&step, typed, PLAIN)?
            }
            None if press == Press::Pointer => self.run.click(&step, &key)?,
            None => {
                // A screen reader's Click goes to the control its cursor is on, which has focus.
                self.run.focus(&step, &key)?;
                self.run.rt.accessibility_action(&key, Ak::Click, None);
                self.run.rt.frame(FRAME);
                self.run.settle(&step)?
            }
        };
        if let Some(to) = control.to.filter(|&to| to != self.page) {
            self.page = to;
            self.changes += 1;
        }
        self.expect(&step, &tree)?;
        let key = self.key_of(&step, &control.name)?;
        self.run.focused(&step, &key, press != Press::Pointer)
    }
}
