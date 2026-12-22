use rune::rune_json::Value;
use rune::{Key, Mods, Runtime};

use super::overlay::{PLAIN, PatternRun, SHIFT, center};
use super::{GROUP, PatternError, PatternReport, all, states};
use crate::keys;

const LINK: &str = "link";
const SETTLE_SLACK: f64 = 0.15;

/// One hover card shared by two link triggers, as vercel's fixture has it, with a second
/// trigger, Tab stops around the first and something to press outside.
#[derive(Clone, Debug)]
pub struct HoverCardPattern {
    /// The first trigger, a `link` that the check hovers, presses, reaches by Tab and presses
    /// Enter on.
    pub trigger_key: String,
    /// The first trigger's accessible name.
    pub trigger_name: String,
    /// The second trigger of the same card, a `link` too, which takes the open card over.
    pub second_trigger_key: String,
    /// The second trigger's accessible name.
    pub second_trigger_name: String,
    /// The Tab stop just before the first trigger.
    pub before_key: String,
    /// The Tab stop just after the first trigger. It is not the second trigger.
    pub after_key: String,
    /// Words the card shows only while it shows from the first trigger, in one node's name.
    pub text: String,
    /// Words the card shows only while it shows from the second trigger.
    pub second_text: String,
    /// The Tab stops of the card's content from the first trigger, in order, at least one.
    /// They are in the tree only while the card shows from the first trigger.
    pub stops: Vec<String>,
    /// A spot away from both triggers and the card, to rest the pointer on and press. Not
    /// focusable, so a press there leaves nothing focused.
    pub away_key: String,
    /// A focusable, pressable element the open card doesn't cover, whose accessible name is the
    /// number of presses it has taken.
    pub outside_key: String,
    /// An element whose accessible name is the number of times the triggers' own press handlers
    /// ran, as a link follows its link on a press or on Enter.
    pub followed_key: String,
    /// Seconds the pointer or keyboard focus rests on a trigger before the card opens. vercel's:
    /// 0.6.
    pub delay: f64,
    /// Seconds a card the pointer opened outlives the pointer leaving the trigger and the card.
    /// vercel's: 0.3. The gap between a trigger and the card is crossed within it.
    pub close_delay: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shows {
    Nothing,
    First,
    Second,
}

pub(super) fn check<S: 'static>(
    rt: &mut Runtime<S>,
    p: &HoverCardPattern,
) -> Result<PatternReport, PatternError> {
    assert!(!p.stops.is_empty(), "fixture needs a Tab stop in the card");
    assert_ne!(
        p.after_key, p.second_trigger_key,
        "fixture's after_key is a trigger"
    );
    let mut check = HoverCardCheck {
        run: PatternRun::new(rt),
        p,
        focus: None,
    };
    check.pointer()?;
    check.keyboard()?;
    check.presses()?;
    check.run.report.result()
}

struct HoverCardCheck<'a, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'a HoverCardPattern,
    focus: Option<Focused>,
}

#[derive(Clone, Debug)]
struct Focused {
    key: String,
    ring: bool,
}

impl<S: 'static> HoverCardCheck<'_, S> {
    fn pointer(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        let early = p.delay - SETTLE_SLACK;
        self.focus_on("at rest on the stop before", &p.before_key, Shows::Nothing)?;

        self.hover("hover the trigger", &p.trigger_key, Shows::Nothing)?;
        self.wait("before the delay", early, Shows::Nothing)?;
        self.wait(
            "after the delay, focus stays",
            SETTLE_SLACK * 1.5,
            Shows::First,
        )?;

        let tree = self.run.settle("the gap")?;
        let trigger = self.run.keyed("the gap", &tree, &p.trigger_key)?;
        let [x, y, w, h] = super::bounds(trigger);
        self.run.hover_at((x + w / 2.0, y + h + 1.0));
        self.expect("the pointer in the gap", Shows::First)?;
        self.wait("crossing the gap", p.close_delay / 2.0, Shows::First)?;
        let tree = self.run.settle("onto the card")?;
        let words = self.text_node("onto the card", &tree, &p.text)?;
        self.run.hover_at(center(words));
        self.expect("the pointer on the card", Shows::First)?;
        self.wait("resting on the card", p.close_delay * 3.0, Shows::First)?;

        self.hover("leave both", &p.away_key, Shows::First)?;
        self.wait(
            "within the close delay",
            p.close_delay - SETTLE_SLACK,
            Shows::First,
        )?;
        self.wait("after the close delay", SETTLE_SLACK * 1.5, Shows::Nothing)?;

        self.hover("hover again", &p.trigger_key, Shows::Nothing)?;
        self.wait("hover again", p.delay + SETTLE_SLACK, Shows::First)?;
        self.hover("the second trigger", &p.second_trigger_key, Shows::Second)?;
        self.wait("on the second trigger", p.close_delay * 2.0, Shows::Second)?;
        self.hover("back on the first", &p.trigger_key, Shows::First)?;
        self.hover("leave again", &p.away_key, Shows::First)?;
        self.wait("closed again", p.close_delay + SETTLE_SLACK, Shows::Nothing)?;

        self.hover("a pass", &p.trigger_key, Shows::Nothing)?;
        self.wait("a pass", early, Shows::Nothing)?;
        self.hover("the pass leaves", &p.away_key, Shows::Nothing)?;
        self.wait("after the pass", p.delay, Shows::Nothing)
    }

    fn keyboard(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        let (first, last) = (&p.stops[0], &p.stops[p.stops.len() - 1]);
        let trigger = &p.trigger_key;
        self.open_by_tab("Tab onto the trigger")?;
        let followed = self.followed("before Enter")?;
        self.key(
            "Enter on the trigger",
            Key::Enter,
            PLAIN,
            trigger,
            Shows::First,
        )?;
        let now = self.followed("Enter follows the trigger")?;
        self.run
            .check("Enter runs the trigger's own press", followed + 1, now)?;

        self.key("Tab into the card", Key::Tab, PLAIN, first, Shows::First)?;
        for stop in &p.stops[1..] {
            self.key(
                &format!("Tab onto {stop}"),
                Key::Tab,
                PLAIN,
                stop,
                Shows::First,
            )?;
        }
        for stop in p.stops[..p.stops.len() - 1].iter().rev() {
            let step = format!("Shift-Tab back onto {stop}");
            self.key(&step, Key::Tab, SHIFT, stop, Shows::First)?;
        }
        self.key(
            "Shift-Tab back to the trigger",
            Key::Tab,
            SHIFT,
            trigger,
            Shows::First,
        )?;
        self.key("Tab in again", Key::Tab, PLAIN, first, Shows::First)?;
        for stop in &p.stops[1..] {
            self.key(
                &format!("Tab again onto {stop}"),
                Key::Tab,
                PLAIN,
                stop,
                Shows::First,
            )?;
        }
        let step = format!("Tab past {last}");
        self.key(&step, Key::Tab, PLAIN, &p.after_key, Shows::Nothing)?;
        self.wait("resting after the card", p.delay * 2.0, Shows::Nothing)?;

        self.focus_on("back to the stop before", &p.before_key, Shows::Nothing)?;
        self.open_by_tab("open for Escape")?;
        self.key(
            "Escape on the trigger",
            Key::Escape,
            PLAIN,
            trigger,
            Shows::Nothing,
        )?;
        self.wait("resting after Escape", p.delay * 2.0, Shows::Nothing)?;

        self.focus_on("refocus the stop before", &p.before_key, Shows::Nothing)?;
        self.open_by_tab("open for Escape inside")?;
        self.key("Tab in for Escape", Key::Tab, PLAIN, first, Shows::First)?;
        self.key(
            "Escape inside the card",
            Key::Escape,
            PLAIN,
            trigger,
            Shows::Nothing,
        )?;

        self.key(
            "Shift-Tab to the stop before",
            Key::Tab,
            SHIFT,
            &p.before_key,
            Shows::Nothing,
        )?;
        self.key(
            "Tab onto the trigger again",
            Key::Tab,
            PLAIN,
            trigger,
            Shows::Nothing,
        )?;
        self.wait("before the delay", p.delay / 2.0, Shows::Nothing)?;
        self.key(
            "Tab on before the delay",
            Key::Tab,
            PLAIN,
            &p.after_key,
            Shows::Nothing,
        )?;
        self.wait("resting after it left", p.delay, Shows::Nothing)?;

        self.focus_on(
            "the stop before, for the pointer",
            &p.before_key,
            Shows::Nothing,
        )?;
        self.hover("the pointer opens it", &p.trigger_key, Shows::Nothing)?;
        self.wait("the pointer opens it", p.delay + SETTLE_SLACK, Shows::First)?;
        self.key(
            "Tab onto the open trigger",
            Key::Tab,
            PLAIN,
            trigger,
            Shows::First,
        )?;
        self.hover("the pointer leaves", &p.away_key, Shows::First)?;
        self.wait("the keyboard keeps it", p.close_delay * 3.0, Shows::First)?;

        self.focus_on(
            "focus the second trigger",
            &p.second_trigger_key,
            Shows::Second,
        )?;
        self.wait("on the second trigger", p.delay * 2.0, Shows::Second)?;
        self.focus_on("focus leaves", &p.before_key, Shows::Nothing)
    }

    fn presses(&mut self) -> Result<(), PatternError> {
        let p = self.p;
        let early = p.delay - SETTLE_SLACK;
        let followed = self.followed("before a press")?;
        self.click("a press on the trigger", &p.trigger_key, Shows::Nothing)?;
        self.wait("a press focuses no card", early, Shows::Nothing)?;
        let now = self.followed("a press follows the trigger")?;
        self.run.check(
            "a press on the trigger runs its own press",
            followed + 1,
            now,
        )?;
        self.wait("the pointer rests on it", SETTLE_SLACK * 1.5, Shows::First)?;
        self.click("a press on the open trigger", &p.trigger_key, Shows::First)?;
        let then = self.followed("a second press follows it")?;
        self.run
            .check("a second press runs its own press", now + 1, then)?;

        let tree = self.run.settle("before a press outside")?;
        let taken = self.run.presses("outside", &tree, &p.outside_key)?;
        self.click("a press outside", &p.outside_key, Shows::Nothing)?;
        let tree = self.run.settle("a press outside goes through")?;
        let now = self.run.presses("outside", &tree, &p.outside_key)?;
        self.run
            .check("a press outside goes through", taken + 1, now)?;

        self.hover(
            "open for a press on nothing",
            &p.trigger_key,
            Shows::Nothing,
        )?;
        let open = p.delay + SETTLE_SLACK;
        self.wait("open for a press on nothing", open, Shows::First)?;
        let step = "a press on a spot that takes no focus";
        self.press(step, &p.away_key, None, Shows::Nothing)?;

        self.hover("open for a press inside", &p.trigger_key, Shows::Nothing)?;
        self.wait(
            "open for a press inside",
            p.delay + SETTLE_SLACK,
            Shows::First,
        )?;
        self.click("a press on a stop in the card", &p.stops[0], Shows::First)?;
        self.hover(
            "the pointer leaves the focused card",
            &p.away_key,
            Shows::First,
        )?;
        self.wait("focus keeps it", p.close_delay * 3.0, Shows::First)?;
        self.focus_on("focus leaves the card", &p.before_key, Shows::Nothing)?;

        self.hover("open for window blur", &p.trigger_key, Shows::Nothing)?;
        self.wait("open for window blur", p.delay + SETTLE_SLACK, Shows::First)?;
        self.run.blur_window("window blur")?;
        self.expect("window blur", Shows::Nothing)
    }

    fn open_by_tab(&mut self, step: &str) -> Result<(), PatternError> {
        let p = self.p;
        self.key(step, Key::Tab, PLAIN, &p.trigger_key, Shows::Nothing)?;
        self.wait(
            &format!("{step}: before the delay"),
            p.delay - SETTLE_SLACK,
            Shows::Nothing,
        )?;
        self.wait(
            &format!("{step}: after the delay"),
            SETTLE_SLACK * 1.5,
            Shows::First,
        )
    }

    fn hover(&mut self, step: &str, key: &str, shows: Shows) -> Result<(), PatternError> {
        self.run.hover(step, key)?;
        self.expect(step, shows)
    }

    fn wait(&mut self, step: &str, seconds: f64, shows: Shows) -> Result<(), PatternError> {
        self.run.wait(step, seconds)?;
        self.expect(step, shows)
    }

    fn key(
        &mut self,
        step: &str,
        key: Key,
        mods: Mods,
        lands: &str,
        shows: Shows,
    ) -> Result<(), PatternError> {
        self.run.rt.key(rune::KeyEvent {
            key: key.clone(),
            mods,
        });
        self.run.rt.frame(super::FRAME);
        self.focus = Some(Focused {
            key: lands.to_owned(),
            ring: true,
        });
        self.expect(step, shows)?;
        self.run.key_up(step, key, mods)?;
        self.expect(&format!("{step}, released"), shows)
    }

    fn focus_on(&mut self, step: &str, key: &str, shows: Shows) -> Result<(), PatternError> {
        self.run.focus(step, key)?;
        self.focus = Some(Focused {
            key: key.to_owned(),
            ring: true,
        });
        self.expect(step, shows)
    }

    fn click(&mut self, step: &str, key: &str, shows: Shows) -> Result<(), PatternError> {
        let focus = Focused {
            key: key.to_owned(),
            ring: false,
        };
        self.press(step, key, Some(focus), shows)
    }

    fn press(
        &mut self,
        step: &str,
        key: &str,
        focus: Option<Focused>,
        shows: Shows,
    ) -> Result<(), PatternError> {
        let (x, y) = self.run.point(step, key)?;
        self.run.hover_at((x, y));
        self.run.rt.pointer_down(x, y);
        self.run.rt.frame(super::FRAME);
        self.focus = focus;
        self.expect(&format!("{step}, pressed"), shows)?;
        self.run.rt.pointer_up(x, y);
        self.run.rt.frame(super::FRAME);
        self.expect(&format!("{step}, released"), shows)
    }

    fn expect(&mut self, step: &str, shows: Shows) -> Result<(), PatternError> {
        let p = self.p;
        let tree = self.run.settle(step)?;
        for (key, name) in [
            (&p.trigger_key, &p.trigger_name),
            (&p.second_trigger_key, &p.second_trigger_name),
        ] {
            self.plain_link(step, &tree, key, name)?;
        }
        let words = [(Shows::First, &p.text), (Shows::Second, &p.second_text)];
        for (from, words) in words {
            let found = !all(&tree, |n| n["name"] == words.as_str()).is_empty();
            self.run
                .check(&format!("{step}: {words:?} reads"), shows == from, found)?;
        }
        for stop in &p.stops {
            let found = !all(&tree, |n| n["key"] == stop.as_str()).is_empty();
            let step = format!("{step}: {stop} is in the tree");
            self.run.check(&step, shows == Shows::First, found)?;
        }
        if let Some((words, at, other)) = match shows {
            Shows::Nothing => None,
            Shows::First => Some((&p.text, &p.trigger_key, &p.second_trigger_key)),
            Shows::Second => Some((&p.second_text, &p.second_trigger_key, &p.trigger_key)),
        } {
            self.plain_card(step, &tree, at)?;
            self.below_and_nearer(step, &tree, words, at, other)?;
        }
        match self.focus.clone() {
            Some(Focused { key, ring }) => self.run.focused(step, &key, ring),
            None => self.run.nothing_focused(step),
        }
    }

    fn plain_card(&mut self, step: &str, tree: &Value, at: &str) -> Result<(), PatternError> {
        let node = self.run.keyed(step, tree, &keys::surface_of(at))?;
        let read = |field: &str| node[field].as_str().unwrap_or_default().to_owned();
        let step = format!("{step}: the card");
        self.run
            .check(&format!("{step}'s role"), GROUP.to_owned(), read("role"))?;
        for field in ["name", "description"] {
            let step = format!("{step}'s {field}");
            self.run.check(&step, String::new(), read(field))?;
        }
        Ok(())
    }

    fn plain_link(
        &mut self,
        step: &str,
        tree: &Value,
        key: &str,
        name: &str,
    ) -> Result<(), PatternError> {
        let node = self.run.keyed(step, tree, key)?;
        let read = |field: &str| node[field].as_str().unwrap_or_default().to_owned();
        self.run.check(
            &format!("{step}: {key}'s role"),
            LINK.to_owned(),
            read("role"),
        )?;
        self.run.check(
            &format!("{step}: {key}'s name"),
            name.to_owned(),
            read("name"),
        )?;
        for field in ["hasPopup", "description"] {
            let step = format!("{step}: {key}'s {field}");
            self.run.check(&step, String::new(), read(field))?;
        }
        let controls = super::named(node, "controls");
        self.run.check(
            &format!("{step}: {key}'s controls"),
            Vec::<String>::new(),
            controls,
        )?;
        let expanded = states(node)
            .into_iter()
            .filter(|state| ["expanded", "collapsed"].contains(state))
            .collect::<Vec<_>>();
        self.run
            .check(&format!("{step}: {key}'s expanded state"), vec![], expanded)
    }

    fn below_and_nearer(
        &mut self,
        step: &str,
        tree: &Value,
        words: &str,
        at: &str,
        other: &str,
    ) -> Result<(), PatternError> {
        let node = self.text_node(step, tree, words)?;
        let ([_, top, _, _], (x, y)) = (super::bounds(node), center(node));
        let trigger = self.run.keyed(step, tree, at)?;
        let [_, ty, _, th] = super::bounds(trigger);
        let step = format!("{step}: {words:?} sits below {at}");
        self.run.check(&step, true, top >= ty + th)?;
        let distance = |node: &Value| {
            let (cx, cy) = center(node);
            (cx - x).hypot(cy - y)
        };
        let other = self.run.keyed(&step, tree, other)?;
        let nearer = distance(trigger) < distance(other);
        self.run.check(
            &format!("{step}, nearer it than the other trigger"),
            true,
            nearer,
        )
    }

    fn followed(&mut self, step: &str) -> Result<u64, PatternError> {
        let tree = self.run.settle(step)?;
        self.run.presses("followed", &tree, &self.p.followed_key)
    }

    fn text_node<'t>(
        &mut self,
        step: &str,
        tree: &'t Value,
        words: &str,
    ) -> Result<&'t Value, PatternError> {
        let found = all(tree, |n| n["name"] == words);
        let step = format!("{step}: a node reads {words:?}");
        self.run.check(&step, true, !found.is_empty())?;
        Ok(found[0])
    }
}
