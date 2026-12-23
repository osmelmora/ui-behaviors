use rune::rune_a11y::Action as Ak;
use rune::rune_json::Value;
use rune::{Key, Mods, PhysicalKeyCode, Runtime};

use super::overlay::{PLAIN, PatternRun, SHIFT};
use super::{
    FRAME, PatternError, PatternReport, all, named, new_words, said, states, with_parents,
};

const BUTTON: &str = "button";
const HEADING: &str = "heading";
const REGION: &str = "region";
const ALT: Mods = Mods { alt: true, ..PLAIN };
const CMD: Mods = Mods { cmd: true, ..PLAIN };

/// An accordion's sections, or with one section and no heading level a collapsible's
/// disclosure button and its panel, between two focusable sentinels.
///
/// The fixture shows three counts in the tree, each as the name of an element: how often the
/// app's change callback ran, once for each section the user expanded or collapsed, how many
/// keys reached the app's own key handler around the accordion, and how often the window's
/// default button was pressed. Build it twice, with Full Keyboard Access on and off: the
/// pattern is the same, and every Tab stop it names needs a key handler for the second run.
/// Put `instant_changes` on an element around the accordion. The check waits 12 frames for
/// a still tree after every step, and Rune eases the layout around a panel that mounts for
/// longer than that.
///
/// Expected values come from here and the patterns' rules, never from `ui-behaviors`.
#[derive(Clone, Debug)]
pub struct AccordionPattern {
    /// The focusable control before the accordion.
    pub before_key: String,
    /// The focusable control after the accordion.
    pub after_key: String,
    /// In order. A group header or a separator row is no section and has no entry here. Names
    /// are unique.
    pub sections: Vec<ExpectedSection>,
    /// How many sections can be expanded at once.
    pub expansion: ExpectedExpansion,
    /// The level of the heading around each header button, `None` for a disclosure button,
    /// which sits in no heading.
    pub heading_level: Option<u32>,
    /// The accordion says "Expanded" or "Collapsed" each time the user turns a section.
    pub announces_disclosure: bool,
    /// Named by how often the app's change callback ran.
    pub changes_key: String,
    /// Named by how many keys reached the app's key handler around the accordion.
    pub app_keys_key: String,
    /// The window's default button, named by its press count.
    pub default_button_key: String,
}

/// One section as the user should meet it.
#[derive(Clone, Debug)]
pub struct ExpectedSection {
    /// The header button's accessible name, which also names its panel.
    pub name: String,
    /// `false` for a section whose header reads as disabled: it takes focus, and nothing the
    /// user does toggles it.
    pub enabled: bool,
    /// Expanded at first.
    pub expanded: bool,
    /// The keys of the controls inside the panel that take focus, in Tab order. Empty when
    /// nothing in it does.
    pub tab_stops: Vec<String>,
}

/// How many sections can be expanded at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExpectedExpansion {
    /// One at most: expanding one collapses the other.
    Single {
        /// `false`: a press leaves the expanded section expanded, and its header reads as
        /// disabled.
        collapsible: bool,
    },
    /// Any number, each on its own.
    Multiple,
}

type Step<T = ()> = Result<T, PatternError>;

#[derive(Clone, Copy)]
enum Turned {
    Expanded,
    Collapsed,
    Nothing,
}

struct Focus<'k> {
    key: &'k str,
    ring: bool,
}

impl<'k> Focus<'k> {
    fn with_ring(key: &'k str) -> Self {
        Focus { key, ring: true }
    }

    fn without_ring(key: &'k str) -> Self {
        Focus { key, ring: false }
    }
}

pub(super) fn check<S: 'static>(
    rt: &mut Runtime<S>,
    p: &AccordionPattern,
) -> Result<PatternReport, PatternError> {
    let mut c = AccordionCheck::new(rt, p)?;
    c.tab_order("at first")?;
    c.keys()?;
    c.inert_keys()?;
    c.pointer()?;
    c.assistive()?;
    c.tab_order("at the end")?;
    c.close_from_inside()?;
    c.tab_order("after closing panels from inside")?;
    c.run.report.result()
}

struct AccordionCheck<'a, 'p, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'p AccordionPattern,
    headers: Vec<String>,
    expanded: Vec<bool>,
    changes: u64,
}

impl<'a, 'p, S: 'static> AccordionCheck<'a, 'p, S> {
    fn new(rt: &'a mut Runtime<S>, p: &'p AccordionPattern) -> Step<Self> {
        let mut run = PatternRun::new(rt);
        let mut names: Vec<_> = p.sections.iter().map(|s| &s.name).collect();
        names.sort();
        names.dedup();
        run.check("fixture: unique names", p.sections.len(), names.len())?;
        let enabled = p.sections.iter().any(|s| s.enabled);
        run.check("fixture: an enabled section", true, enabled)?;
        let open = p.sections.iter().filter(|s| s.expanded).count();
        if let ExpectedExpansion::Single { .. } = p.expansion {
            run.check("fixture: one expanded section at most", true, open <= 1)?;
        }
        let tree = run.settle("start")?;
        let mut headers = Vec::new();
        for section in &p.sections {
            let found = all(&tree, |n| {
                let s = states(n);
                n["role"] == BUTTON
                    && n["name"] == section.name.as_str()
                    && (s.contains(&"expanded") || s.contains(&"collapsed"))
            });
            run.check(
                &format!("start: one header button named {}", section.name),
                1,
                found.len(),
            )?;
            headers.push(found[0]["key"].as_str().unwrap_or_default().to_owned());
        }
        let changes = run.presses("start", &tree, &p.changes_key)?;
        let mut c = AccordionCheck {
            run,
            p,
            headers,
            expanded: p.sections.iter().map(|s| s.expanded).collect(),
            changes,
        };
        c.expect("start", &tree)?;
        Ok(c)
    }

    fn locked(&self, i: usize) -> bool {
        self.p.expansion == ExpectedExpansion::Single { collapsible: false } && self.expanded[i]
    }

    fn reads_disabled(&self, i: usize) -> bool {
        !self.p.sections[i].enabled || self.locked(i)
    }

    fn turn(&mut self, i: usize) -> Turned {
        if self.reads_disabled(i) {
            return Turned::Nothing;
        }
        if self.expanded[i] {
            self.expanded[i] = false;
            self.changes += 1;
            return Turned::Collapsed;
        }
        if let ExpectedExpansion::Single { .. } = self.p.expansion {
            for open in self.expanded.iter_mut().filter(|open| **open) {
                *open = false;
                self.changes += 1;
            }
        }
        self.expanded[i] = true;
        self.changes += 1;
        Turned::Expanded
    }

    fn expect(&mut self, step: &str, tree: &Value) -> Step {
        let p = self.p;
        let mut observed = Vec::new();
        let mut expected = Vec::new();
        for (i, section) in p.sections.iter().enumerate() {
            let found = with_parents(tree, |n| n["key"] == self.headers[i].as_str());
            self.run.check(
                &format!("{step}: one node keyed {}", self.headers[i]),
                1,
                found.len(),
            )?;
            let (header, parent) = found[0];
            let s = states(header);
            let state = match (s.contains(&"expanded"), s.contains(&"collapsed")) {
                (true, false) => "expanded",
                (false, true) => "collapsed",
                _ => "neither or both",
            };
            let heading = parent
                .filter(|parent| parent["role"] == HEADING)
                .map(|parent| {
                    let children = parent["children"].as_array().map_or(0, <[_]>::len);
                    (parent["level"].as_u64(), children)
                });
            let panels: Vec<String> = all(tree, |n| {
                n["role"] == REGION && n["name"] == section.name.as_str()
            })
            .iter()
            .map(|n| n["key"].as_str().unwrap_or_default().to_owned())
            .collect();
            let controls = named(header, "controls");
            observed.push((
                header["name"].as_str().unwrap_or_default().to_owned(),
                header["role"].as_str().unwrap_or_default().to_owned(),
                state,
                s.contains(&"disabled"),
                heading,
                panels.len(),
                controls == panels,
            ));
            expected.push((
                section.name.clone(),
                BUTTON.to_owned(),
                if self.expanded[i] {
                    "expanded"
                } else {
                    "collapsed"
                },
                self.reads_disabled(i),
                p.heading_level.map(|level| (Some(u64::from(level)), 1)),
                usize::from(self.expanded[i]),
                true,
            ));
        }
        self.run.check(
            &format!(
                "{step}: the sections (name, role, state, disabled, heading level and child \
                 count, panels named by the header, controls names exactly those panels)"
            ),
            expected,
            observed,
        )?;
        let changes = self.run.presses(step, tree, &p.changes_key)?;
        self.run
            .check(&format!("{step}: change callbacks"), self.changes, changes)?;
        let defaults = self.run.presses(step, tree, &p.default_button_key)?;
        self.run
            .check(&format!("{step}: default button presses"), 0, defaults)
    }

    fn after(
        &mut self,
        step: &str,
        turned: Turned,
        focus: Focus<'_>,
        input: impl FnOnce(&mut PatternRun<'a, S>) -> Step<Value>,
    ) -> Step {
        let before = said(&self.run.settle(step)?);
        let tree = input(&mut self.run)?;
        self.run.focused(step, focus.key, focus.ring)?;
        self.expect(step, &tree)?;
        let words = match turned {
            Turned::Expanded => Some("Expanded"),
            Turned::Collapsed => Some("Collapsed"),
            Turned::Nothing => None,
        }
        .filter(|_| self.p.announces_disclosure)
        .map(str::to_owned);
        let new = new_words(said(&tree), &before);
        self.run
            .check(&format!("{step}: what was said"), words, new)
    }

    fn app_keys(&mut self, step: &str) -> Step<u64> {
        // Rune re-runs the view after a key only when something consumed it, and the keys
        // counted here are the ones nothing in the accordion consumed.
        self.run.rt.invalidate();
        let tree = self.run.settle(step)?;
        self.run.presses(step, &tree, &self.p.app_keys_key)
    }

    fn focus_header(&mut self, i: usize) -> Step {
        let header = self.headers[i].clone();
        let step = format!("focus {}", self.p.sections[i].name);
        self.after(&step, Turned::Nothing, Focus::with_ring(&header), |run| {
            run.focus(&step, &header)
        })
    }

    fn tab_order(&mut self, when: &str) -> Step {
        let p = self.p;
        let mut stops = Vec::new();
        for (i, section) in p.sections.iter().enumerate() {
            stops.push(self.headers[i].clone());
            if self.expanded[i] {
                stops.extend(section.tab_stops.iter().cloned());
            }
        }
        let step = format!("{when}: focus before");
        self.run.focus(&step, &p.before_key)?;
        for to in stops.iter().chain([&p.after_key]) {
            let step = format!("{when}: Tab onto {to}");
            self.after(&step, Turned::Nothing, Focus::with_ring(to), |run| {
                run.key(&step, Key::Tab, PLAIN)
            })?;
        }
        for to in stops.iter().rev().chain([&p.before_key]) {
            let step = format!("{when}: Shift+Tab onto {to}");
            self.after(&step, Turned::Nothing, Focus::with_ring(to), |run| {
                run.key(&step, Key::Tab, SHIFT)
            })?;
        }
        Ok(())
    }

    fn keys(&mut self) -> Step {
        for i in 0..self.p.sections.len() {
            let name = self.p.sections[i].name.clone();
            let header = self.headers[i].clone();
            self.focus_header(i)?;
            let before = self.app_keys(&format!("before the keys on {name}"))?;
            for (label, key, code) in [
                ("Enter", Key::Enter, PhysicalKeyCode::Enter),
                ("Space", Key::Text(" ".into()), PhysicalKeyCode::Space),
            ] {
                let step = format!("{label} on {name}");
                let turned = self.turn(i);
                let pressed = key.clone();
                self.after(&step, turned, Focus::with_ring(&header), |run| {
                    run.key(&step, pressed, PLAIN)
                })?;
                let step = format!("{label} released on {name}");
                let released = key.clone();
                self.after(&step, Turned::Nothing, Focus::with_ring(&header), |run| {
                    run.key_up(&step, released, PLAIN)
                })?;
                let step = format!("{label} held on {name}: its repeat");
                self.after(&step, Turned::Nothing, Focus::with_ring(&header), |run| {
                    run.physical_key(&step, code, key.clone(), PLAIN, true, true)?;
                    run.physical_key(&step, code, key, PLAIN, false, false)
                })?;
            }
            let after = self.app_keys(&format!("after the keys on {name}"))?;
            self.run.check(
                &format!("the keys on {name}: keys that reached the app"),
                0,
                after - before,
            )?;
        }
        Ok(())
    }

    fn inert_keys(&mut self) -> Step {
        let at = (0..self.p.sections.len())
            .find(|&i| self.p.sections[i].enabled)
            .expect("the fixture has an enabled section");
        let header = self.headers[at].clone();
        self.focus_header(at)?;
        let letter = self.p.sections[at]
            .name
            .chars()
            .next()
            .unwrap_or('x')
            .to_lowercase()
            .to_string();
        for (held, mods, key) in [
            ("", PLAIN, Key::Down),
            ("", PLAIN, Key::Up),
            ("", PLAIN, Key::Right),
            ("", PLAIN, Key::Left),
            ("", PLAIN, Key::Home),
            ("", PLAIN, Key::End),
            ("", PLAIN, Key::Text(letter)),
            ("Shift+", SHIFT, Key::Enter),
            ("Shift+", SHIFT, Key::Text(" ".into())),
            ("Alt+", ALT, Key::Enter),
            ("Cmd+", CMD, Key::Enter),
        ] {
            let step = format!("{held}{key:?} does nothing on a header");
            let before = self.app_keys(&step)?;
            self.after(&step, Turned::Nothing, Focus::with_ring(&header), |run| {
                run.key(&step, key, mods)
            })?;
            let after = self.app_keys(&step)?;
            self.run.check(
                &format!("{step}: keys that reached the app"),
                1,
                after - before,
            )?;
        }
        Ok(())
    }

    fn pointer(&mut self) -> Step {
        for i in 0..self.p.sections.len() {
            let name = self.p.sections[i].name.clone();
            let header = self.headers[i].clone();
            for round in ["a press", "another press"] {
                let step = format!("{round} on {name}, down");
                let point = self.run.point(&step, &header)?;
                self.after(
                    &step,
                    Turned::Nothing,
                    Focus::without_ring(&header),
                    |run| {
                        run.hover_at(point);
                        run.rt.pointer_down(point.0, point.1);
                        run.rt.frame(FRAME);
                        run.settle(&step)
                    },
                )?;
                let step = format!("{round} on {name}, up");
                let turned = self.turn(i);
                self.after(&step, turned, Focus::without_ring(&header), |run| {
                    run.rt.pointer_up(point.0, point.1);
                    run.rt.frame(FRAME);
                    run.settle(&step)
                })?;
            }
        }
        Ok(())
    }

    fn assistive(&mut self) -> Step {
        let before = self.p.before_key.clone();
        self.run
            .focus("focus before, away from the headers", &before)?;
        for i in 0..self.p.sections.len() {
            let name = self.p.sections[i].name.clone();
            let header = self.headers[i].clone();
            for action in [Ak::Click, Ak::Click, Ak::Expand, Ak::Collapse, Ak::Expand] {
                let turns = match action {
                    Ak::Expand => !self.expanded[i],
                    Ak::Collapse => self.expanded[i],
                    _ => true,
                };
                let turned = if turns { self.turn(i) } else { Turned::Nothing };
                let step = format!("an assistive {action:?} on {name}");
                self.after(&step, turned, Focus::with_ring(&before), |run| {
                    run.rt.accessibility_action(&header, action, None);
                    run.rt.frame(FRAME);
                    run.settle(&step)
                })?;
            }
        }
        Ok(())
    }

    /// The APG patterns don't say where focus goes when a panel that holds it closes. Here it
    /// returns to the panel's header, as vercel's panel returns it.
    fn close_from_inside(&mut self) -> Step {
        for i in 0..self.p.sections.len() {
            let Some(inside) = self.p.sections[i].tab_stops.first().cloned() else {
                continue;
            };
            let name = self.p.sections[i].name.clone();
            let header = self.headers[i].clone();
            if !self.expanded[i] {
                if self.reads_disabled(i) {
                    continue;
                }
                self.focus_header(i)?;
                let step = format!("Enter expands {name} to close it from inside");
                let turned = self.turn(i);
                self.after(&step, turned, Focus::with_ring(&header), |run| {
                    run.key(&step, Key::Enter, PLAIN)
                })?;
            }
            let single = matches!(self.p.expansion, ExpectedExpansion::Single { .. });
            let closer = if !self.reads_disabled(i) {
                Some((i, Ak::Collapse))
            } else if single {
                (0..self.p.sections.len())
                    .find(|&j| j != i && !self.reads_disabled(j))
                    .map(|j| (j, Ak::Expand))
            } else {
                None
            };
            let Some((j, action)) = closer else {
                continue;
            };
            let step = format!("focus {inside}, inside {name}");
            self.after(&step, Turned::Nothing, Focus::with_ring(&inside), |run| {
                run.focus(&step, &inside)
            })?;
            let on = self.headers[j].clone();
            let step = format!(
                "an assistive {action:?} on {} closes {name} from inside",
                self.p.sections[j].name
            );
            let turned = self.turn(j);
            self.after(&step, turned, Focus::with_ring(&header), |run| {
                run.rt.accessibility_action(&on, action, None);
                run.rt.frame(FRAME);
                run.settle(&step)
            })?;
        }
        Ok(())
    }
}
