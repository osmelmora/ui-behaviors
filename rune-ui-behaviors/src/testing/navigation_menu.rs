use rune::rune_json::Value;
use rune::{Key, Mods, Runtime};

use super::overlay::{PLAIN, PatternRun, SHIFT};
use super::{
    ExpectedOrientation, FRAME, PatternError, PatternReport, actions, all, bounds, named, states,
};

const NAVIGATION: &str = "navigation";
const LIST: &str = "list";
const LIST_ITEM: &str = "list-item";
const BUTTON: &str = "button";
const LINK: &str = "link";
const MENU_ROLES: [&str; 4] = [
    "menu",
    "menu-item",
    "menu-item-check-box",
    "menu-item-radio",
];
const SLACK: f64 = 0.1;
const REST: f64 = 0.1;
/// The timers count whole milliseconds, so a sample this far short of one comes before it.
const SHORT_OF: f64 = 0.002;
const WARM_FOR: f64 = 0.3;
/// A key the library sends arrives in the frame of the handler or the poll that sends it. The
/// focus it moves and the popup it closes settle in the frames after.
const FRAMES_A_SENT_KEY_TAKES: usize = 3;

/// A link as the user should meet it, in the bar or in a panel.
#[derive(Clone, Debug)]
pub struct ExpectedNavLink {
    /// Its element's key, which the check focuses and presses.
    pub key: String,
    /// Its accessible name.
    pub name: String,
    /// It is the link to the page the app shows at the start, which reads as the current page
    /// (`current` `page`, vercel's `aria-current="page"`) while it shows. One link at most.
    pub current: bool,
}

/// A trigger as the user should meet it, with its panel's links.
#[derive(Clone, Debug)]
pub struct ExpectedNavTrigger {
    /// Its element's key, which the check focuses, presses and hovers.
    pub key: String,
    /// Its accessible name.
    pub name: String,
    /// The links its panel holds, in order, at least two. They are in the tree only while the
    /// panel shows, and Tab reaches each.
    pub links: Vec<ExpectedNavLink>,
}

/// One top-level item of the bar.
#[derive(Clone, Debug)]
pub enum ExpectedNavItem {
    /// A trigger and its panel.
    Trigger(ExpectedNavTrigger),
    /// A link.
    Link(ExpectedNavLink),
}

/// A navigation menu's bar of triggers and links, by vercel's navigation menu specs and the
/// WAI-ARIA disclosure navigation menu, with Tab stops around it and things to press outside.
#[derive(Clone, Debug)]
pub struct NavigationMenuPattern {
    /// The bar's element, a `navigation` landmark named [`name`](Self::name) holding one
    /// `list` of `list-item`s, each holding one item. A trigger's item also holds its open
    /// panel, after the trigger.
    pub nav_key: String,
    /// The landmark's name.
    pub name: String,
    /// The bar's items in order. The first two are triggers and the last is a link. The first
    /// trigger's panel reaches past the second trigger along the bar, so the pointer crosses
    /// the second trigger on its way down to it (beside it, on a vertical bar). Every panel fits
    /// where it opens, below a horizontal bar lined up with its trigger's start, and beside a
    /// vertical one at its inline end.
    pub items: Vec<ExpectedNavItem>,
    /// The Tab stop just before the bar.
    pub before_key: String,
    /// The Tab stop just after the bar.
    pub after_key: String,
    /// A spot away from the bar and every panel, to rest the pointer on. Not focusable.
    pub away_key: String,
    /// A focusable, pressable element no panel covers, named by the number of presses it took.
    pub outside_key: String,
    /// An element named by the accessible name of the link the app followed last.
    pub followed_key: String,
    /// Seconds the pointer rests on a trigger before its panel opens. vercel's: 0.05. At least
    /// [`NavigationMenuPattern::SHORTEST_DELAY`].
    pub delay: f64,
    /// Seconds a panel the pointer opened outlives the pointer leaving the triggers and the
    /// panel. vercel's: 0.05. At least [`NavigationMenuPattern::SHORTEST_DELAY`].
    pub close_delay: f64,
    /// The bar's orientation.
    pub orientation: ExpectedOrientation,
    /// The window is laid out right to left.
    pub rtl: bool,
}

impl NavigationMenuPattern {
    /// The shortest [`delay`](Self::delay) and [`close_delay`](Self::close_delay) the check can
    /// time: a step tells a wait from no wait by waiting a few frames short of a timer.
    pub const SHORTEST_DELAY: f64 = 0.3;
}

/// `routed`: following a link makes it the current page.
pub(super) fn check<S: 'static>(
    rt: &mut Runtime<S>,
    p: &NavigationMenuPattern,
    routed: bool,
) -> Result<PatternReport, PatternError> {
    let triggers: Vec<&ExpectedNavTrigger> = (p.items.iter())
        .filter_map(|item| match item {
            ExpectedNavItem::Trigger(trigger) => Some(trigger),
            ExpectedNavItem::Link(_) => None,
        })
        .collect();
    assert!(
        matches!(
            p.items.as_slice(),
            [
                ExpectedNavItem::Trigger(_),
                ExpectedNavItem::Trigger(_),
                ..,
                ExpectedNavItem::Link(_)
            ]
        ),
        "fixture needs two triggers first and a link last"
    );
    assert!(
        triggers.iter().all(|t| t.links.len() >= 2),
        "fixture needs two links in every panel"
    );
    let links = (p.items.iter()).flat_map(|item| match item {
        ExpectedNavItem::Trigger(trigger) => trigger.links.iter().collect(),
        ExpectedNavItem::Link(link) => vec![link],
    });
    let current: Vec<String> = (links.filter(|link| link.current))
        .map(|link| link.key.clone())
        .collect();
    assert!(current.len() <= 1, "fixture marks one current link at most");
    let shortest = NavigationMenuPattern::SHORTEST_DELAY;
    assert!(
        p.delay >= shortest && p.close_delay >= shortest,
        "fixture's delays are too short to tell"
    );
    let mut check = NavCheck {
        run: PatternRun::new(rt),
        p,
        triggers,
        open: None,
        focus: None,
        current: current.into_iter().next(),
        routed,
    };
    check.pointer()?;
    check.presses()?;
    check.keyboard()?;
    check.arrows()?;
    check.links()?;
    check.run.report.result()
}

struct NavCheck<'a, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'a NavigationMenuPattern,
    triggers: Vec<&'a ExpectedNavTrigger>,
    open: Option<usize>,
    focus: Option<(String, bool)>,
    /// The key of the link to the page the app shows.
    current: Option<String>,
    routed: bool,
}

struct Path {
    start: (f32, f32),
    end: (f32, f32),
}

struct Arrows {
    next: Key,
    previous: Key,
    open: Key,
}

impl<S: 'static> NavCheck<'_, S> {
    fn t(&self, i: usize) -> &str {
        &self.triggers[i].key
    }

    fn link(&self, i: usize, at: usize) -> &str {
        &self.triggers[i].links[at].key
    }

    fn last_item(&self) -> &str {
        match self.p.items.last() {
            Some(ExpectedNavItem::Link(link)) => &link.key,
            _ => unreachable!("checked in check"),
        }
    }

    fn after_item(&self, i: usize) -> &str {
        match self.p.items.get(i + 1) {
            Some(item) => item_key(item),
            None => &self.p.after_key,
        }
    }

    fn arrow_keys(&self) -> Arrows {
        let (start, end) = match self.p.rtl {
            false => (Key::Left, Key::Right),
            true => (Key::Right, Key::Left),
        };
        match self.p.orientation {
            ExpectedOrientation::Horizontal => Arrows {
                next: end,
                previous: start,
                open: Key::Down,
            },
            ExpectedOrientation::Vertical => Arrows {
                next: Key::Down,
                previous: Key::Up,
                open: end,
            },
        }
    }

    fn pointer(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        let (t0, t1) = (self.t(0).to_owned(), self.t(1).to_owned());
        self.focus_on("at rest on the stop before", &p.before_key, None)?;

        self.hover("hover the first trigger", &t0, None)?;
        self.wait("before the delay", p.delay - SLACK, None)?;
        self.wait("after the delay, focus stays", SLACK * 2.0, Some(0))?;
        self.hover("onto the second trigger", &t1, Some(1))?;
        self.hover("back onto the first trigger", &t0, Some(0))?;

        let along = self.along_the_bar("along the bar")?;
        self.point("to the first trigger's far end", along.start, Some(0))?;
        self.point("along the bar onto the second", along.end, Some(1))?;

        self.hover("back for a crossing", &t0, Some(0))?;
        let crossing = self.crossing("a crossing")?;
        let apex = "the first trigger's corner toward the panel";
        self.point(apex, crossing.start, Some(0))?;
        self.run.hover_at(crossing.end);
        let crossed_at = self.run.rt.clock();
        self.open = Some(0);
        self.expect("crossing the second trigger to the panel")?;
        self.short_of_the_rest(crossed_at)?;
        self.wait("resting on the crossed trigger", SHORT_OF * 2.0, Some(1))?;

        self.hover("leave the bar", &p.away_key, Some(1))?;
        self.wait("within the close delay", p.close_delay - SLACK, Some(1))?;
        self.wait("after the close delay", SLACK * 2.0, None)?;
        self.hover("back at once, warm", &t0, Some(0))?;

        let first_link = self.link(0, 0).to_owned();
        self.hover("into the panel", &first_link, Some(0))?;
        self.wait("resting in the panel", p.close_delay * 3.0, Some(0))?;
        self.hover("leave the panel", &p.away_key, Some(0))?;
        self.wait("closed again", p.close_delay + SLACK, None)?;
        self.wait("cold again", WARM_FOR, None)?;

        self.hover("hover once more", &t0, None)?;
        self.wait("hover once more", p.delay + SLACK, Some(0))?;
        self.focus_on("focus a link of the panel", &first_link, Some(0))?;
        self.hover("the pointer leaves the focused panel", &p.away_key, Some(0))?;
        self.wait("focus keeps it", p.close_delay * 3.0, Some(0))?;
        self.focus_on("focus leaves the menu", &p.before_key, None)?;
        self.wait("cold before a pass", WARM_FOR, None)?;

        self.hover("a pass", &t1, None)?;
        self.wait("a pass", p.delay - SLACK, None)?;
        self.hover("the pass leaves", &p.away_key, None)?;
        self.wait("after the pass", p.delay * 2.0, None)?;

        self.hover("hover open with focus outside", &t0, None)?;
        self.wait("hover open with focus outside", p.delay + SLACK, Some(0))?;
        let moved = "focus moves to another control outside the menu";
        self.focus_on(moved, &p.after_key, None)
    }

    fn presses(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        let t0 = self.t(0).to_owned();
        self.click("a press opens", &t0, Some(0))?;
        self.click("a second press closes", &t0, None)?;
        self.wait("the pointer resting opens nothing", p.delay * 2.0, None)?;

        self.hover("away for a hover open", &p.away_key, None)?;
        self.hover("hover open", &t0, None)?;
        self.wait("hover open", p.delay + SLACK, Some(0))?;
        self.click("a press on the hover-opened trigger keeps it", &t0, Some(0))?;
        self.hover("the pointer leaves the pressed panel", &p.away_key, Some(0))?;
        self.wait("the press keeps it", p.close_delay * 3.0, Some(0))?;

        let tree = self.run.settle("before a press outside")?;
        let taken = self.run.presses("outside", &tree, &p.outside_key)?;
        self.click("a press outside", &p.outside_key, None)?;
        let tree = self.run.settle("a press outside goes through")?;
        let now = self.run.presses("outside", &tree, &p.outside_key)?;
        self.run
            .check("a press outside goes through", taken + 1, now)?;

        self.wait("cold before Escape", WARM_FOR, None)?;
        self.hover("hover open for Escape", &t0, None)?;
        self.wait("hover open for Escape", p.delay + SLACK, Some(0))?;
        self.key("Escape", Key::Escape, PLAIN, None, None)?;
        let (x, y) = self.run.point("the pointer rests", &t0)?;
        self.point("the pointer rests", (x + 3.0, y), None)?;
        self.wait("closed while the pointer rests", p.delay * 2.0, None)?;

        self.click("open for window blur", &t0, Some(0))?;
        self.run.blur_window("window blur")?;
        self.expect("window blur leaves it open")?;
        self.run.rt.window_focus(true);
        self.run.rt.frame(super::FRAME);
        self.expect("the window back")
    }

    fn keyboard(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        let (t0, t1) = (self.t(0).to_owned(), self.t(1).to_owned());
        self.focus_on("the stop before", &p.before_key, None)?;
        let keys: Vec<String> = p.items.iter().map(|i| item_key(i).to_owned()).collect();
        for key in &keys {
            self.tab(&format!("Tab onto {key}"), key, None)?;
        }
        self.tab("Tab past the bar", &p.after_key, None)?;

        self.focus_on("focus the first trigger", &t0, None)?;
        self.key("Enter opens", Key::Enter, PLAIN, Some(&t0), Some(0))?;
        let links: Vec<String> = self.triggers[0]
            .links
            .iter()
            .map(|l| l.key.clone())
            .collect();
        for link in &links {
            self.tab(&format!("Tab onto {link}"), link, Some(0))?;
        }
        let after = self.after_item(0).to_owned();
        self.tab("Tab past the panel", &after, Some(0))?;
        let last = links[links.len() - 1].clone();
        self.shift_tab("Shift-Tab back into the panel", &last, Some(0))?;
        for link in links[..links.len() - 1].iter().rev() {
            self.shift_tab(&format!("Shift-Tab onto {link}"), link, Some(0))?;
        }
        self.shift_tab("Shift-Tab back to the trigger", &t0, Some(0))?;

        let space = Key::Text(" ".into());
        self.key("Space closes", space.clone(), PLAIN, Some(&t0), None)?;
        self.key("Space opens", space.clone(), PLAIN, Some(&t0), Some(0))?;
        self.focus_on("focus the second trigger", &t1, Some(0))?;
        self.key("Enter switches", Key::Enter, PLAIN, Some(&t1), Some(1))?;
        let last_item = self.last_item().to_owned();
        self.focus_on("focus the last item", &last_item, Some(1))?;
        self.tab("Tab past the last item", &p.after_key, None)?;

        self.focus_on("focus for Escape inside", &t0, None)?;
        self.key(
            "open for Escape inside",
            Key::Enter,
            PLAIN,
            Some(&t0),
            Some(0),
        )?;
        let first = self.link(0, 0).to_owned();
        self.tab("Tab in for Escape", &first, Some(0))?;
        self.key("Escape inside", Key::Escape, PLAIN, Some(&t0), None)?;
        self.key("open for Escape", Key::Enter, PLAIN, Some(&t0), Some(0))?;
        self.key("Escape on the trigger", Key::Escape, PLAIN, Some(&t0), None)?;
        let open = "open for Escape on another item";
        self.key(open, Key::Enter, PLAIN, Some(&t0), Some(0))?;
        self.focus_on("focus another item", &last_item, Some(0))?;
        let escape = "Escape on another item";
        self.key(escape, Key::Escape, PLAIN, Some(&t0), None)?;

        self.focus_on("focus for focus out", &t1, None)?;
        self.key("open for focus out", Key::Enter, PLAIN, Some(&t1), Some(1))?;
        self.shift_tab("Shift-Tab along the bar", &t0, Some(1))?;
        self.shift_tab("Shift-Tab out of the bar", &p.before_key, None)
    }

    fn arrows(&mut self) -> Result<(), PatternError> {
        let Arrows {
            next,
            previous,
            open,
        } = self.arrow_keys();
        let t0 = self.t(0).to_owned();
        let keys: Vec<String> = self
            .p
            .items
            .iter()
            .map(|i| item_key(i).to_owned())
            .collect();
        self.focus_on("arrows from the first trigger", &t0, None)?;
        self.key(
            "previous at the first item",
            previous.clone(),
            PLAIN,
            Some(&t0),
            None,
        )?;
        for key in &keys[1..] {
            self.key(
                &format!("next onto {key}"),
                next.clone(),
                PLAIN,
                Some(key),
                None,
            )?;
        }
        let last = keys[keys.len() - 1].clone();
        self.key(
            "next at the last item",
            next.clone(),
            PLAIN,
            Some(&last),
            None,
        )?;
        let before_last = keys[keys.len() - 2].clone();
        self.key(
            "previous",
            previous.clone(),
            PLAIN,
            Some(&before_last),
            None,
        )?;
        self.key("Home", Key::Home, PLAIN, Some(&t0), None)?;
        self.key("End", Key::End, PLAIN, Some(&last), None)?;
        self.focus_on("back to the first trigger", &t0, None)?;

        let links: Vec<String> = self.triggers[0]
            .links
            .iter()
            .map(|l| l.key.clone())
            .collect();
        self.key(
            "the arrow that opens",
            open.clone(),
            PLAIN,
            Some(&links[0]),
            Some(0),
        )?;
        self.key(
            "Up at the first link",
            Key::Up,
            PLAIN,
            Some(&links[0]),
            Some(0),
        )?;
        self.key(
            "Down to the next link",
            Key::Down,
            PLAIN,
            Some(&links[1]),
            Some(0),
        )?;
        self.key(
            "Up to the previous link",
            Key::Up,
            PLAIN,
            Some(&links[0]),
            Some(0),
        )?;
        let last_link = links[links.len() - 1].clone();
        self.key(
            "End in the panel",
            Key::End,
            PLAIN,
            Some(&last_link),
            Some(0),
        )?;
        self.key(
            "Down at the last link",
            Key::Down,
            PLAIN,
            Some(&last_link),
            Some(0),
        )?;
        self.key(
            "Home in the panel",
            Key::Home,
            PLAIN,
            Some(&links[0]),
            Some(0),
        )?;
        self.key("Escape back", Key::Escape, PLAIN, Some(&t0), None)?;
        self.key("Enter opens again", Key::Enter, PLAIN, Some(&t0), Some(0))?;
        self.key(
            "the arrow on the open trigger",
            open,
            PLAIN,
            Some(&links[0]),
            Some(0),
        )?;
        self.key("Escape again", Key::Escape, PLAIN, Some(&t0), None)
    }

    fn links(&mut self) -> Result<(), PatternError> {
        let t0 = self.t(0).to_owned();
        let first = self.link(0, 0).to_owned();
        self.key("open to follow", Key::Enter, PLAIN, Some(&t0), Some(0))?;
        self.tab("Tab onto a link", &first, Some(0))?;
        self.follows(&first);
        self.key("Enter follows the link", Key::Enter, PLAIN, Some(&t0), None)?;
        let name = self.triggers[0].links[0].name.clone();
        self.followed("Enter follows the link", &name)?;

        let second = self.link(0, 1).to_owned();
        self.click("open for a press on a link", &t0, Some(0))?;
        self.follows(&second);
        self.press_to(
            "a press follows a link",
            &second,
            Some((t0.clone(), false)),
            None,
        )?;
        let name = self.triggers[0].links[1].name.clone();
        self.followed("a press follows a link", &name)?;

        let last = self.last_item().to_owned();
        let name = match self.p.items.last() {
            Some(ExpectedNavItem::Link(link)) => link.name.clone(),
            _ => unreachable!("checked in check"),
        };
        self.click("open for the bar's link", &t0, Some(0))?;
        self.follows(&last);
        self.press_to(
            "a press on the bar's link",
            &last,
            Some((last.clone(), false)),
            None,
        )?;
        self.followed("a press on the bar's link", &name)
    }

    fn along_the_bar(&mut self, step: &str) -> Result<Path, PatternError> {
        let tree = self.run.settle(step)?;
        let (t0, t1) = (self.t(0).to_owned(), self.t(1).to_owned());
        let [ax, ay, aw, ah] = bounds(self.run.keyed(step, &tree, &t0)?);
        let [bx, by, bw, _] = bounds(self.run.keyed(step, &tree, &t1)?);
        let (start, end) = match self.p.orientation {
            ExpectedOrientation::Horizontal => {
                let y = ay + ah / 2.0;
                match bx > ax {
                    true => ((ax + aw - 2.0, y), (bx + 2.0, y + 1.0)),
                    false => ((ax + 2.0, y), (bx + bw - 2.0, y + 1.0)),
                }
            }
            ExpectedOrientation::Vertical => {
                let x = ax + aw / 2.0;
                ((x, ay + ah - 2.0), (x + 1.0, by + 2.0))
            }
        };
        Ok(Path { start, end })
    }

    /// The crossing that began at `crossed_at` still holds just short of the rest. The rest is
    /// shorter than the frames a step takes to settle, so this one steps frame by frame from the
    /// crossing and reads the tree with none to settle.
    fn short_of_the_rest(&mut self, crossed_at: f64) -> Result<(), PatternError> {
        let step = "crossing, just short of a rest";
        let at = crossed_at + REST - SHORT_OF;
        while at - self.run.rt.clock() > SHORT_OF / 2.0 {
            let dt = (at - self.run.rt.clock()).min(FRAME);
            self.run.rt.frame(dt);
        }
        let tree = self.run.rt.accessibility_json();
        for i in 0..self.triggers.len() {
            self.trigger(step, &tree, i)?;
        }
        Ok(())
    }

    fn crossing(&mut self, step: &str) -> Result<Path, PatternError> {
        let tree = self.run.settle(step)?;
        let (t0, t1) = (self.t(0).to_owned(), self.t(1).to_owned());
        let [ax, ay, aw, ah] = bounds(self.run.keyed(step, &tree, &t0)?);
        let [bx, by, bw, bh] = bounds(self.run.keyed(step, &tree, &t1)?);
        let (start, end) = match self.p.orientation {
            ExpectedOrientation::Horizontal => match bx > ax {
                true => ((ax + aw - 2.0, ay + 2.0), (bx + 6.0, by + bh - 2.0)),
                false => ((ax + 2.0, ay + 2.0), (bx + bw - 6.0, by + bh - 2.0)),
            },
            ExpectedOrientation::Vertical => match self.p.rtl {
                false => ((ax + 10.0, ay + ah - 2.0), (bx + bw - 2.0, by + 2.0)),
                true => ((ax + aw - 10.0, ay + ah - 2.0), (bx + 2.0, by + 2.0)),
            },
        };
        Ok(Path { start, end })
    }

    fn hover(&mut self, step: &str, key: &str, open: Option<usize>) -> Result<(), PatternError> {
        self.run.hover(step, key)?;
        self.open = open;
        self.expect(step)
    }

    fn point(
        &mut self,
        step: &str,
        at: (f32, f32),
        open: Option<usize>,
    ) -> Result<(), PatternError> {
        self.run.hover_at(at);
        self.open = open;
        self.expect(step)
    }

    fn wait(&mut self, step: &str, seconds: f64, open: Option<usize>) -> Result<(), PatternError> {
        self.run.wait(step, seconds)?;
        self.open = open;
        self.expect(step)
    }

    fn focus_on(&mut self, step: &str, key: &str, open: Option<usize>) -> Result<(), PatternError> {
        self.run.focus(step, key)?;
        self.focus = Some((key.to_owned(), true));
        self.open = open;
        self.expect(step)
    }

    fn tab(&mut self, step: &str, lands: &str, open: Option<usize>) -> Result<(), PatternError> {
        self.key(step, Key::Tab, PLAIN, Some(lands), open)
    }

    fn shift_tab(
        &mut self,
        step: &str,
        lands: &str,
        open: Option<usize>,
    ) -> Result<(), PatternError> {
        self.key(step, Key::Tab, SHIFT, Some(lands), open)
    }

    fn key(
        &mut self,
        step: &str,
        key: Key,
        mods: Mods,
        lands: Option<&str>,
        open: Option<usize>,
    ) -> Result<(), PatternError> {
        self.run.rt.key(rune::KeyEvent {
            key: key.clone(),
            mods,
        });
        for _ in 0..FRAMES_A_SENT_KEY_TAKES {
            self.run.rt.frame(super::FRAME);
        }
        if let Some(lands) = lands {
            self.focus = Some((lands.to_owned(), true));
        }
        self.open = open;
        self.expect(step)?;
        self.run.key_up(step, key, mods)?;
        self.expect(&format!("{step}, released"))
    }

    fn click(&mut self, step: &str, key: &str, open: Option<usize>) -> Result<(), PatternError> {
        self.press_to(step, key, Some((key.to_owned(), false)), open)
    }

    fn press_to(
        &mut self,
        step: &str,
        key: &str,
        focus: Option<(String, bool)>,
        open: Option<usize>,
    ) -> Result<(), PatternError> {
        let (x, y) = self.run.point(step, key)?;
        self.run.hover_at((x, y));
        self.run.rt.pointer_down(x, y);
        self.run.rt.frame(super::FRAME);
        self.run.rt.pointer_up(x, y);
        self.run.rt.frame(super::FRAME);
        self.focus = focus;
        self.open = open;
        self.expect(&format!("{step}, released"))
    }

    /// The app follows the link keyed `key` next.
    fn follows(&mut self, key: &str) {
        if self.routed {
            self.current = Some(key.to_owned());
        }
    }

    fn followed(&mut self, step: &str, name: &str) -> Result<(), PatternError> {
        let tree = self.run.settle(step)?;
        let node = self.run.keyed(step, &tree, &self.p.followed_key)?;
        let followed = node["name"].as_str().unwrap_or_default().to_owned();
        self.run.check(
            &format!("{step}: the link the app followed"),
            name.to_owned(),
            followed,
        )
    }

    fn expect(&mut self, step: &str) -> Result<(), PatternError> {
        let p = self.p;
        let tree = self.run.settle(step)?;
        self.landmark(step, &tree)?;
        for i in 0..self.triggers.len() {
            self.trigger(step, &tree, i)?;
        }
        for item in &p.items {
            if let ExpectedNavItem::Link(link) = item {
                self.link_reads(step, &tree, link)?;
            }
        }
        self.current_page(step, &tree)?;
        let menus = all(&tree, |n| MENU_ROLES.iter().any(|role| n["role"] == *role)).len();
        self.run
            .check(&format!("{step}: nodes that read as a menu"), 0, menus)?;
        match self.focus.clone() {
            Some((key, ring)) => self.run.focused(step, &key, ring),
            None => self.run.nothing_focused(step),
        }
    }

    fn landmark(&mut self, step: &str, tree: &Value) -> Result<(), PatternError> {
        let p = self.p;
        let nav = self.run.keyed(step, tree, &p.nav_key)?;
        let read = |field: &str| nav[field].as_str().unwrap_or_default().to_owned();
        self.run.check(
            &format!("{step}: the bar's role"),
            NAVIGATION.to_owned(),
            read("role"),
        )?;
        self.run.check(
            &format!("{step}: the bar's name"),
            p.name.clone(),
            read("name"),
        )?;
        let landmarks = all(tree, |n| n["role"] == NAVIGATION).len();
        self.run
            .check(&format!("{step}: navigation landmarks"), 1, landmarks)?;
        let children: Vec<&Value> = nav["children"].as_array().into_iter().flatten().collect();
        let roles: Vec<&str> = children
            .iter()
            .map(|c| c["role"].as_str().unwrap_or_default())
            .collect();
        self.run
            .check(&format!("{step}: what the bar holds"), vec![LIST], roles)?;
        let items = children[0]["children"].as_array().into_iter().flatten();
        let read: Vec<(String, String, String)> = items
            .map(|item| {
                let role = item["role"].as_str().unwrap_or_default().to_owned();
                let inner = item["children"].as_array().and_then(|c| c.first());
                let held = |field: &str| {
                    inner
                        .and_then(|n| n[field].as_str())
                        .unwrap_or_default()
                        .to_owned()
                };
                (role, held("role"), held("key"))
            })
            .collect();
        let expected: Vec<(String, String, String)> = (p.items.iter())
            .map(|item| {
                let role = match item {
                    ExpectedNavItem::Trigger(_) => BUTTON,
                    ExpectedNavItem::Link(_) => LINK,
                };
                (
                    LIST_ITEM.to_owned(),
                    role.to_owned(),
                    item_key(item).to_owned(),
                )
            })
            .collect();
        self.run.check(
            &format!("{step}: the list's items and what each holds"),
            expected,
            read,
        )
    }

    fn trigger(&mut self, step: &str, tree: &Value, i: usize) -> Result<(), PatternError> {
        let expected = self.triggers[i];
        let open = self.open == Some(i);
        let node = self.run.keyed(step, tree, &expected.key)?;
        let key = &expected.key;
        let read = |field: &str| node[field].as_str().unwrap_or_default().to_owned();
        self.run.check(
            &format!("{step}: {key}'s role"),
            BUTTON.to_owned(),
            read("role"),
        )?;
        self.run.check(
            &format!("{step}: {key}'s name"),
            expected.name.clone(),
            read("name"),
        )?;
        self.run.check(
            &format!("{step}: {key}'s hasPopup"),
            String::new(),
            read("hasPopup"),
        )?;
        let state = match open {
            true => "expanded",
            false => "collapsed",
        };
        let expansion: Vec<&str> = (states(node).into_iter())
            .filter(|s| ["expanded", "collapsed"].contains(s))
            .collect();
        self.run.check(
            &format!("{step}: {key}'s expanded state"),
            vec![state],
            expansion,
        )?;
        self.run.check(
            &format!("{step}: {key} takes focus"),
            true,
            actions(node).contains(&"focus"),
        )?;
        let controls = named(node, "controls");
        let panel_links = expected.links.iter();
        for link in panel_links {
            let found = all(tree, |n| n["key"] == link.key.as_str());
            let step = format!("{step}: {} is in the tree", link.key);
            self.run.check(&step, open, !found.is_empty())?;
        }
        if !open {
            return self.run.check(
                &format!("{step}: what {key} controls"),
                Vec::<String>::new(),
                controls,
            );
        }
        self.run.check(
            &format!("{step}: how many panels {key} controls"),
            1,
            controls.len(),
        )?;
        let panel = self.run.keyed(step, tree, &controls[0])?;
        let links: Vec<(String, String)> = all(panel, |n| n["role"] == LINK)
            .iter()
            .map(|n| {
                let read = |field: &str| n[field].as_str().unwrap_or_default().to_owned();
                (read("key"), read("name"))
            })
            .collect();
        let expected_links: Vec<(String, String)> = (expected.links.iter())
            .map(|link| (link.key.clone(), link.name.clone()))
            .collect();
        self.run.check(
            &format!("{step}: the links of the panel {key} controls"),
            expected_links,
            links,
        )?;
        self.in_its_list_item(step, tree, key, &controls[0])?;
        self.placed(step, node, panel)
    }

    fn in_its_list_item(
        &mut self,
        step: &str,
        tree: &Value,
        trigger: &str,
        panel: &str,
    ) -> Result<(), PatternError> {
        let nav = self.run.keyed(step, tree, &self.p.nav_key)?;
        let items = nav["children"][0]["children"]
            .as_array()
            .into_iter()
            .flatten();
        let keys = |item: &Value| -> Vec<String> {
            let held = item["children"].as_array().into_iter().flatten();
            held.map(|n| n["key"].as_str().unwrap_or_default().to_owned())
                .collect()
        };
        let held = (items.map(keys)).find(|held| held.first().is_some_and(|k| k == trigger));
        self.run.check(
            &format!("{step}: what {trigger}'s list item holds"),
            Some(vec![trigger.to_owned(), panel.to_owned()]),
            held,
        )
    }

    fn placed(&mut self, step: &str, trigger: &Value, panel: &Value) -> Result<(), PatternError> {
        let [tx, ty, tw, th] = bounds(trigger);
        let [px, py, pw, _] = bounds(panel);
        let (side, lined_up) = match (self.p.orientation, self.p.rtl) {
            (ExpectedOrientation::Horizontal, false) => {
                (py >= ty + th - 1.0, (px - tx).abs() <= 1.0)
            }
            (ExpectedOrientation::Horizontal, true) => {
                (py >= ty + th - 1.0, (px + pw - (tx + tw)).abs() <= 1.0)
            }
            (ExpectedOrientation::Vertical, false) => (px >= tx + tw - 1.0, (py - ty).abs() <= 1.0),
            (ExpectedOrientation::Vertical, true) => (px + pw <= tx + 1.0, (py - ty).abs() <= 1.0),
        };
        self.run.check(
            &format!("{step}: the panel opens on its side of the trigger"),
            true,
            side,
        )?;
        self.run.check(
            &format!("{step}: the panel lines up with the trigger's start"),
            true,
            lined_up,
        )
    }

    fn link_reads(
        &mut self,
        step: &str,
        tree: &Value,
        link: &ExpectedNavLink,
    ) -> Result<(), PatternError> {
        let node = self.run.keyed(step, tree, &link.key)?;
        let read = |field: &str| node[field].as_str().unwrap_or_default().to_owned();
        let key = &link.key;
        self.run.check(
            &format!("{step}: {key}'s role"),
            LINK.to_owned(),
            read("role"),
        )?;
        self.run.check(
            &format!("{step}: {key}'s name"),
            link.name.clone(),
            read("name"),
        )?;
        self.run.check(
            &format!("{step}: {key} takes focus"),
            true,
            actions(node).contains(&"focus"),
        )
    }

    /// The current page's link reads as the current page while it shows, and no other link or
    /// trigger in the bar or the open panel says it is current. Other nodes keep their own
    /// `current`: a step in a progress list inside a panel isn't the menu's.
    fn current_page(&mut self, step: &str, tree: &Value) -> Result<(), PatternError> {
        let in_bar = |key: &str| {
            (self.p.items.iter())
                .any(|item| matches!(item, ExpectedNavItem::Link(link) if link.key == key))
        };
        let in_open_panel = |key: &str| {
            (self.open).is_some_and(|i| self.triggers[i].links.iter().any(|l| l.key == key))
        };
        let expected: Vec<(String, String)> = (self.current.iter())
            .filter(|key| in_bar(key) || in_open_panel(key))
            .map(|key| (key.clone(), "page".to_owned()))
            .collect();
        let triggers = self.triggers.clone();
        let trigger = |key: &str| triggers.iter().any(|t| t.key == key);
        let menus = |n: &Value| {
            n["role"] == LINK || (n["role"] == BUTTON && trigger(n["key"].as_str().unwrap_or("")))
        };
        let nav = self.run.keyed(step, tree, &self.p.nav_key)?;
        let read: Vec<(String, String)> = all(nav, |n| menus(n) && !n["current"].is_null())
            .iter()
            .map(|n| {
                let read = |field: &str| n[field].as_str().unwrap_or_default().to_owned();
                (read("key"), read("current"))
            })
            .collect();
        self.run.check(
            &format!("{step}: what reads as the current page"),
            expected,
            read,
        )
    }
}

fn item_key(item: &ExpectedNavItem) -> &str {
    match item {
        ExpectedNavItem::Trigger(trigger) => &trigger.key,
        ExpectedNavItem::Link(link) => &link.key,
    }
}
