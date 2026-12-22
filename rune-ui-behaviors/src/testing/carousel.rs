use rune::rune_a11y::Action as Ak;
use rune::rune_json::Value;
use rune::{Key, KeyEvent, Runtime};
use ui_behaviors::LayoutDirection;

use super::overlay::{PLAIN, PatternRun, SHIFT, center};
use super::tabs::ExpectedOrientation;
use super::{
    ExpectedEdge, GROUP, PatternError, PatternReport, actions, all, bounds, new_words, said, states,
};

const REGION: &str = "region";
const BUTTON: &str = "button";
const TABLIST: &str = "tab-list";
const TAB: &str = "tab";
/// Longer than a glide across every slide, whose last part alone Rune animates.
const GLIDE_SECONDS: f64 = 1.5;
/// The check looks at a rotating carousel every few frames.
const LOOK_FRAMES: usize = 6;
/// How far a page may turn from when its time is up: what [`LOOK_FRAMES`] can miss twice, and the
/// frames an input takes.
const TURN_SLACK: f64 = 0.25;

/// A carousel of two pages or more, by the APG's carousel pattern with a tab list of indicators,
/// and vercel's carousel. The check reads which slides assistive technology finds, and where
/// they lie, never where the slides are scrolled to.
///
/// The fixture starts at rest on its first page, with every slide sized to its share of the
/// viewport. Expected values come from here and the pattern's rules, never from `ui-behaviors`.
#[derive(Clone, Debug)]
pub struct CarouselPattern {
    /// The region that holds the carousel and its controls.
    pub root_key: String,
    /// The region's accessible name.
    pub name: String,
    /// What the region is described as: "carousel".
    pub description: String,
    /// The slides' accessible names, in order. Unique.
    pub slides: Vec<String>,
    /// What each slide is described as: "slide".
    pub slide_description: String,
    /// How many slides a page shows.
    pub per_page: usize,
    /// The axis the slides run along, which sets the arrows that turn the page.
    pub orientation: ExpectedOrientation,
    /// The layout direction, which swaps Left and Right.
    pub direction: LayoutDirection,
    /// What Next does on the last page and Previous on the first: with [`ExpectedEdge::Clamp`]
    /// the button reads disabled there and still takes focus.
    pub edge: ExpectedEdge,
    /// The Previous button.
    pub previous_key: String,
    /// The Previous button's accessible name.
    pub previous_name: String,
    /// The Next button.
    pub next_key: String,
    /// The Next button's accessible name.
    pub next_name: String,
    /// The tab list of indicators.
    pub indicators_key: String,
    /// The indicators' accessible names, one per page, in order.
    pub indicators: Vec<String>,
    /// What is said as each page comes up, in order. Each unlike the others.
    pub said: Vec<String>,
}

/// A carousel that also turns by itself, by the APG's auto-rotating carousel and vercel's: each
/// page shows for an interval, and after the last comes the first whatever the carousel's edge.
///
/// The fixture has just been drawn, on screen, with the pointer away from the carousel and
/// nothing focused. It plays from the start, so no one asks for less motion. The system's
/// keyboard navigation is on, so Tab visits buttons.
#[derive(Clone, Debug)]
pub struct RotatingCarouselPattern {
    /// The carousel.
    pub carousel: CarouselPattern,
    /// How long each page shows, in seconds. 3 or more, and finite: the check waits half of that
    /// for a page to come to rest, and reads it before the next turn.
    pub interval: f64,
    /// A Tab stop outside the region, just before it. Tab from it lands on the button.
    pub before_key: String,
    /// The button that stops and starts the rotation, inside the region.
    pub play_key: String,
    /// The button's accessible name while the carousel turns by itself.
    pub stop_name: String,
    /// The button's accessible name while it doesn't.
    pub start_name: String,
}

impl CarouselPattern {
    fn pages(&self) -> usize {
        self.slides.len().div_ceil(self.per_page.max(1))
    }

    /// The slides in view on `page`: the last page is full.
    fn shown(&self, page: usize) -> Vec<&str> {
        let full = self.slides.len().saturating_sub(self.per_page);
        let from = (page * self.per_page).min(full);
        let shown = self.slides[from..].iter().take(self.per_page);
        shown.map(String::as_str).collect()
    }

    /// The keys for the page after and the page before.
    fn arrows(&self) -> [Key; 2] {
        match (self.orientation, self.direction) {
            (ExpectedOrientation::Vertical, _) => [Key::Down, Key::Up],
            (_, LayoutDirection::LeftToRight) => [Key::Right, Key::Left],
            (_, LayoutDirection::RightToLeft) => [Key::Left, Key::Right],
        }
    }
}

pub(super) fn check<S: 'static>(
    rt: &mut Runtime<S>,
    p: &CarouselPattern,
) -> Result<PatternReport, PatternError> {
    let c = CarouselCheck::new(rt, p, None)?;
    c.the_user_turns_it()
}

pub(super) fn check_rotation<S: 'static>(
    rt: &mut Runtime<S>,
    p: &RotatingCarouselPattern,
) -> Result<PatternReport, PatternError> {
    let opened = rt.clock();
    let mut c = CarouselCheck::new(rt, &p.carousel, Some(p))?;
    c.it_turns_by_itself(p, opened)?;
    c.the_pointer_holds_the_page(p)?;
    c.focus_stops_it_and_the_button_starts_it(p)?;
    c.a_step_stops_it(p)?;
    c.the_user_turns_it()
}

struct CarouselCheck<'a, 'p, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'p CarouselPattern,
    rotation: Option<&'p RotatingCarouselPattern>,
    /// It turns by itself, or waits to.
    playing: bool,
    /// When the page last turned by itself.
    turned_at: f64,
    page: usize,
    /// Where the first slide shown starts on every page, along the carousel.
    rests_at: f32,
    heard: String,
}

impl<'a, 'p, S: 'static> CarouselCheck<'a, 'p, S> {
    fn new(
        rt: &'a mut Runtime<S>,
        p: &'p CarouselPattern,
        rotation: Option<&'p RotatingCarouselPattern>,
    ) -> Result<Self, PatternError> {
        let mut run = PatternRun::new(rt);
        run.settle_waits_first = GLIDE_SECONDS;
        if let Some(rotation) = rotation {
            let interval = rotation.interval;
            let fits = interval.is_finite() && interval >= 2.0 * GLIDE_SECONDS;
            run.check(
                "fixture: a finite interval of 3 seconds or more",
                true,
                fits,
            )?;
        }
        run.check("fixture: slides to a page", true, p.per_page > 0)?;
        run.check("fixture: two pages or more", true, p.pages() > 1)?;
        let mut names = p.slides.clone();
        names.sort();
        names.dedup();
        run.check("fixture: unique names", p.slides.len(), names.len())?;
        run.check("fixture: words per page", p.pages(), p.said.len())?;
        let tree = run.settle("start")?;
        let heard = said(&tree);
        let mut c = CarouselCheck {
            run,
            p,
            rotation,
            playing: rotation.is_some(),
            turned_at: 0.0,
            page: 0,
            rests_at: 0.0,
            heard,
        };
        let root = c.run.keyed("start", &tree, &p.root_key)?;
        c.rests_at = c.first_slide_starts_at("start", root)?;
        c.expect("start", &tree, None)?;
        Ok(c)
    }

    fn first_slide_starts_at(&mut self, step: &str, root: &Value) -> Result<f32, PatternError> {
        let name = self.p.shown(self.page)[0];
        let found = all(root, |n| n["role"] == GROUP && n["name"] == name);
        self.run
            .check(&format!("{step}: a slide named {name}"), 1, found.len())?;
        let [x, y, w, _] = bounds(found[0]);
        Ok(match (self.p.orientation, self.p.direction) {
            (ExpectedOrientation::Vertical, _) => y,
            (_, LayoutDirection::LeftToRight) => x,
            (_, LayoutDirection::RightToLeft) => x + w,
        })
    }

    /// The whole carousel on the page it should be on, and what was said on the way.
    fn expect(&mut self, step: &str, tree: &Value, says: Option<&str>) -> Result<(), PatternError> {
        let p = self.p;
        let root = self.run.keyed(step, tree, &p.root_key)?;
        self.run.check(
            &format!("{step}: the region's role, name and description"),
            [REGION, &p.name, &p.description].map(str::to_owned),
            ["role", "name", "roleDescription"].map(|field| text(root, field)),
        )?;
        // A slide by its name or by what it is described as, so one nobody expected shows too.
        let slides: Vec<(String, String)> = all(root, |n| {
            let named = p.slides.iter().any(|slide| n["name"] == slide.as_str());
            n["role"] == GROUP && (named || n["roleDescription"] == p.slide_description.as_str())
        })
        .into_iter()
        .map(|n| (text(n, "name"), text(n, "roleDescription")))
        .collect();
        let shown = (p.shown(self.page).into_iter())
            .map(|slide| (slide.to_owned(), p.slide_description.clone()))
            .collect();
        self.run.check(
            &format!("{step}: the slides a reader finds, and what each is"),
            shown,
            slides,
        )?;
        let starts_at = self.first_slide_starts_at(step, root)?;
        self.run.check(
            &format!(
                "{step}: the page rests where the first did, at {}",
                self.rests_at
            ),
            true,
            (starts_at - self.rests_at).abs() < 1.0,
        )?;
        self.button(step, tree, &p.previous_key, &p.previous_name, 0)?;
        self.button(step, tree, &p.next_key, &p.next_name, p.pages() - 1)?;
        self.indicators(step, root)?;
        self.play_button(step, root)?;
        let now = said(tree);
        self.run.check(
            &format!("{step}: what a reader hears"),
            says.map(str::to_owned),
            new_words(now.clone(), &self.heard),
        )?;
        self.heard = now;
        Ok(())
    }

    /// A button that goes nowhere from `last`, unless the carousel wraps.
    fn button(
        &mut self,
        step: &str,
        tree: &Value,
        key: &str,
        name: &str,
        last: usize,
    ) -> Result<(), PatternError> {
        let node = self.run.keyed(step, tree, key)?;
        let disabled = self.p.edge == ExpectedEdge::Clamp && self.page == last;
        self.run.check(
            &format!("{step}: {key}'s role, name, whether disabled and whether it takes focus"),
            (BUTTON.to_owned(), name.to_owned(), disabled, true),
            (
                text(node, "role"),
                text(node, "name"),
                states(node).contains(&"disabled"),
                actions(node).contains(&"focus"),
            ),
        )
    }

    /// The button that stops and starts a rotation, named by what a press on it does.
    fn play_button(&mut self, step: &str, root: &Value) -> Result<(), PatternError> {
        let Some(rotation) = self.rotation else {
            return Ok(());
        };
        let key = &rotation.play_key;
        let node = self.run.keyed(step, root, key)?;
        let name = match self.playing {
            true => &rotation.stop_name,
            false => &rotation.start_name,
        };
        self.run.check(
            &format!("{step}: {key}'s role and name, and whether it takes focus"),
            (BUTTON.to_owned(), name.clone(), true),
            (
                text(node, "role"),
                text(node, "name"),
                actions(node).contains(&"focus"),
            ),
        )
    }

    fn indicators(&mut self, step: &str, root: &Value) -> Result<(), PatternError> {
        let p = self.p;
        let list = self.run.keyed(step, root, &p.indicators_key)?;
        let along = match p.orientation {
            ExpectedOrientation::Horizontal => "horizontal",
            ExpectedOrientation::Vertical => "vertical",
        };
        self.run.check(
            &format!("{step}: the indicators' role and orientation, and whether they have a name"),
            (TABLIST.to_owned(), along.to_owned(), true),
            (
                text(list, "role"),
                text(list, "orientation"),
                !text(list, "name").is_empty(),
            ),
        )?;
        let tabs = all(list, |n| n["role"] == TAB).into_iter();
        let expected: Vec<(String, bool)> = (p.indicators.iter().enumerate())
            .map(|(page, name)| (name.clone(), page == self.page))
            .collect();
        self.run.check(
            &format!("{step}: one indicator per page, and which is selected"),
            expected,
            tabs.map(|n| (text(n, "name"), states(n).contains(&"selected")))
                .collect(),
        )
    }

    /// Where a step one way goes from the page shown, or `None` at an end it stops at.
    fn next(&self, forward: bool) -> Option<usize> {
        let pages = self.p.pages();
        match (forward, self.page, self.p.edge) {
            (true, page, ExpectedEdge::Clamp) if page + 1 == pages => None,
            (false, 0, ExpectedEdge::Clamp) => None,
            (true, page, _) => Some((page + 1) % pages),
            (false, page, _) => Some((page + pages - 1) % pages),
        }
    }

    /// `tree` after a step that goes to `to`, or nowhere, and says the page it comes to.
    fn turned(&mut self, step: &str, tree: &Value, to: Option<usize>) -> Result<(), PatternError> {
        let p = self.p;
        self.page = to.unwrap_or(self.page);
        self.expect(step, tree, to.map(|page| p.said[page].as_str()))
    }

    fn press(&mut self, step: &str, forward: bool) -> Result<(), PatternError> {
        let to = self.next(forward);
        let key = match forward {
            true => &self.p.next_key,
            false => &self.p.previous_key,
        };
        self.run.rt.accessibility_action(key, Ak::Click, None);
        self.run.rt.frame(super::FRAME);
        let tree = self.run.settle(step)?;
        self.turned(step, &tree, to)
    }

    /// Every way the user turns the page.
    fn the_user_turns_it(mut self) -> Result<PatternReport, PatternError> {
        self.the_buttons_turn_each_page()?;
        self.the_keys_turn_the_page()?;
        self.the_indicators_are_tabs()?;
        self.run.report.result()
    }

    /// When the page turns by itself, unless it hasn't by `until`.
    fn turn_by(&mut self, step: &str, until: f64) -> Result<Option<f64>, PatternError> {
        while self.run.rt.clock() < until {
            for _ in 0..LOOK_FRAMES {
                self.run.rt.frame(super::FRAME);
            }
            let tree = self.run.rt.accessibility_json();
            let list = self.run.keyed(step, &tree, &self.p.indicators_key)?;
            let tabs = all(list, |n| n["role"] == TAB);
            let on = (tabs.iter()).position(|tab| states(tab).contains(&"selected"));
            if on != Some(self.page) {
                return Ok(Some(self.run.rt.clock()));
            }
        }
        Ok(None)
    }

    /// The page turns by itself between `from` and `due`, give or take, to the next one, or from
    /// the last to the first. Nothing is said.
    fn turns(&mut self, step: &str, from: f64, due: f64) -> Result<(), PatternError> {
        let turned_at = self.turn_by(step, due + TURN_SLACK)?;
        let came = match turned_at {
            None => "not yet",
            Some(at) if at < from - TURN_SLACK => "too soon",
            Some(_) => "on time",
        };
        self.run.check(
            &format!("{step}: the page turns by itself when its time is up"),
            "on time",
            came,
        )?;
        self.turned_at = turned_at.unwrap_or(due);
        self.page = (self.page + 1) % self.p.pages();
        let tree = self.run.settle(step)?;
        self.expect(step, &tree, None)
    }

    /// The page doesn't turn for two intervals.
    fn stays(
        &mut self,
        step: &str,
        rotation: &RotatingCarouselPattern,
    ) -> Result<(), PatternError> {
        let until = self.run.rt.clock() + 2.0 * rotation.interval;
        let turned = self.turn_by(step, until)?.is_some();
        let what = format!("{step}: whether the page turns by itself");
        self.run.check(&what, false, turned)?;
        let tree = self.run.settle(step)?;
        self.expect(step, &tree, None)
    }

    /// Through every page and back to the first. The first page's time ran from the opening,
    /// before the check did.
    fn it_turns_by_itself(
        &mut self,
        rotation: &RotatingCarouselPattern,
        opened: f64,
    ) -> Result<(), PatternError> {
        let due = opened + rotation.interval;
        self.turns("page 1", due, due)?;
        for page in 2..=self.p.pages() {
            let due = self.turned_at + rotation.interval;
            self.turns(&format!("page {page}"), due, due)?;
        }
        Ok(())
    }

    /// The page keeps the time it had left, with the pointer over a button or over the slides.
    fn the_pointer_holds_the_page(
        &mut self,
        rotation: &RotatingCarouselPattern,
    ) -> Result<(), PatternError> {
        let step = "the pointer over the carousel";
        let due = self.turned_at + rotation.interval;
        self.run.hover(step, &self.p.next_key)?;
        let left = due - self.run.rt.clock();
        self.stays(step, rotation)?;
        self.run.rt.pointer_leave();
        let due = self.run.rt.clock() + left;
        self.turns("the pointer gone again", due, due)?;
        let step = "the pointer over a slide";
        let due = self.turned_at + rotation.interval;
        let tree = self.run.rt.accessibility_json();
        let root = self.run.keyed(step, &tree, &self.p.root_key)?;
        let name = self.p.shown(self.page)[0];
        let found = all(root, |n| n["role"] == GROUP && n["name"] == name);
        self.run
            .check(&format!("{step}: a slide named {name}"), 1, found.len())?;
        let point = center(found[0]);
        self.run.hover_at(point);
        let left = due - self.run.rt.clock();
        self.stays(step, rotation)?;
        self.run.rt.pointer_leave();
        let due = self.run.rt.clock() + left;
        self.turns("the pointer off the slide", due, due)
    }

    fn focus_stops_it_and_the_button_starts_it(
        &mut self,
        rotation: &RotatingCarouselPattern,
    ) -> Result<(), PatternError> {
        let key = &rotation.play_key;
        let step = "Tab into the carousel";
        // Not settled first: a page that turns as it settles would hide what went wrong.
        self.focus_now(&rotation.before_key);
        self.run.rt.key(KeyEvent {
            key: Key::Tab,
            mods: PLAIN,
        });
        self.run.rt.frame(super::FRAME);
        self.run.focused(step, key, true)?;
        self.playing = false;
        self.stays(step, rotation)?;
        let step = format!("Space on {key}");
        let due = self.run.rt.clock() + rotation.interval;
        let tree = self.run.space(&step)?;
        self.playing = true;
        self.expect(&step, &tree, None)?;
        self.run.focused(&step, key, true)?;
        self.turns(&format!("{step}, an interval later"), due, due)?;
        for playing in [false, true] {
            self.run.rt.accessibility_action(key, Ak::Click, None);
            self.run.rt.frame(super::FRAME);
            let step = format!(
                "a reader's press on {key}, to {}",
                match playing {
                    true => "start",
                    false => "stop",
                }
            );
            self.playing = playing;
            let tree = self.run.settle(&step)?;
            self.expect(&step, &tree, None)?;
        }
        let step = "keyboard focus on Next";
        self.focus_now(&rotation.before_key);
        self.focus_now(&self.p.next_key);
        self.playing = false;
        self.stays(step, rotation)?;
        self.run.rt.accessibility_action(key, Ak::Click, None);
        self.run.rt.frame(super::FRAME);
        self.playing = true;
        let step = format!("a reader's press on {key}, to start, with focus on Next");
        let tree = self.run.settle(&step)?;
        self.expect(&step, &tree, None)
    }

    /// Focus with its ring on `key`, one frame later and not settled.
    fn focus_now(&mut self, key: &str) {
        let key = key.to_owned();
        self.run.rt.update(move |_, tx| tx.focus(key, true));
        self.run.rt.frame(super::FRAME);
    }

    /// Next, or Previous where the carousel stops at its last page.
    fn a_step_stops_it(&mut self, rotation: &RotatingCarouselPattern) -> Result<(), PatternError> {
        self.playing = false;
        let (step, forward) = match self.next(true) {
            Some(_) => ("Next while it turns by itself", true),
            None => ("Previous while it turns by itself", false),
        };
        self.press(step, forward)?;
        self.stays(step, rotation)?;
        while self.page != 0 {
            self.press("Previous back to the first page", false)?;
        }
        Ok(())
    }

    /// Next to the last page and past it, then Previous to the first and past it.
    fn the_buttons_turn_each_page(&mut self) -> Result<(), PatternError> {
        for (name, forward) in [("Next", true), ("Previous", false)] {
            for _ in 0..self.p.pages() {
                let step = format!("{name} on page {}", self.page + 1);
                self.press(&step, forward)?;
            }
        }
        while self.page != 0 {
            self.press("Previous back to the first page", false)?;
        }
        Ok(())
    }

    /// With focus on a button: what bubbles from a slide's control arrives alike.
    fn the_keys_turn_the_page(&mut self) -> Result<(), PatternError> {
        let last = self.p.pages() - 1;
        let [after, before] = self.p.arrows();
        let next_key = self.p.next_key.clone();
        self.run.focus("focus on Next", &next_key)?;
        for (name, key) in [
            ("the arrow on", after.clone()),
            ("the arrow back", before.clone()),
            ("the arrow back from the first page", before),
            ("End", Key::End),
            ("End on the last page", Key::End),
            ("the arrow on from the last page", after.clone()),
            ("Home", Key::Home),
            ("Home on the first page", Key::Home),
        ] {
            let to = match key {
                Key::Home => Some(0),
                Key::End => Some(last),
                ref key => self.next(*key == after),
            };
            let to = to.filter(|&to| to != self.page);
            let tree = self.run.key(name, key, PLAIN)?;
            self.turned(name, &tree, to)?;
            self.run.focused(name, &next_key, true)?;
        }
        Ok(())
    }

    /// Focus follows the selected tab, whose name says the page, so nothing else is said.
    fn the_indicators_are_tabs(&mut self) -> Result<(), PatternError> {
        let last = self.p.pages() - 1;
        let [after, before] = self.p.arrows();
        let step = "focus on the selected indicator";
        let tree = self.run.settle(step)?;
        let tabs = self.tab_keys(step, &tree)?;
        self.run.focus(step, &tabs[self.page])?;
        for (name, key, to) in [
            ("the arrow on from an indicator", after, Some(1)),
            ("the arrow back from an indicator", before, Some(0)),
            ("End on an indicator", Key::End, Some(last)),
            ("Home on an indicator", Key::Home, Some(0)),
        ] {
            let tree = self.run.key(name, key, PLAIN)?;
            self.page = to.unwrap_or(self.page);
            self.expect(name, &tree, None)?;
            self.run.focused(name, &tabs[self.page], true)?;
        }
        let tree = self.run.key("End before Tab", Key::End, PLAIN)?;
        self.page = last;
        self.expect("End before Tab", &tree, None)?;
        for (name, mods, back) in [
            ("Tab off the indicators", PLAIN, SHIFT),
            ("Shift-Tab off the indicators", SHIFT, PLAIN),
        ] {
            self.run.key(name, Key::Tab, mods)?;
            let on_a_tab = (self.run.rt.elements().iter())
                .any(|e| e.focused && e.key.as_ref().is_some_and(|key| tabs.contains(key)));
            self.run.check(
                &format!("{name}: the indicators are one Tab stop"),
                false,
                on_a_tab,
            )?;
            let step = format!("{name} and back");
            self.run.key(&step, Key::Tab, back)?;
            self.run.focused(&step, &tabs[last], true)?;
        }
        let step = "a press on the first indicator";
        let tree = self.run.click(step, &tabs[0])?;
        self.page = 0;
        self.expect(step, &tree, None)
    }

    fn tab_keys(&mut self, step: &str, tree: &Value) -> Result<Vec<String>, PatternError> {
        let list = self.run.keyed(step, tree, &self.p.indicators_key)?;
        let keys: Vec<String> = all(list, |n| n["role"] == TAB)
            .into_iter()
            .map(|n| text(n, "key"))
            .collect();
        self.run.check(
            &format!("{step}: every indicator has a key"),
            false,
            keys.iter().any(String::is_empty),
        )?;
        Ok(keys)
    }
}

fn text(node: &Value, field: &str) -> String {
    node[field].as_str().unwrap_or_default().to_owned()
}
