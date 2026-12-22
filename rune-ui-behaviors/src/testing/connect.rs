use rune::rune_json::Value;
use rune::{Key, Runtime};

use super::overlay::{PLAIN, PatternRun};
use super::{FRAME, PatternError, PatternReport, all, said, states};

const BUTTON: &str = "button";
const ASSERTIVE: &str = "live-assertive";
/// How far a drag goes from its source before it heads for the target, in window points.
const DETOUR: f32 = 48.0;

/// Ports on a board that the user joins with a line, by vercel's `createConnect` and its docs,
/// with the press that starts and ends a line that this crate adds. The APG has no pattern for
/// one, so this checks what the crate's docs promise through what a reader and the keyboard meet.
///
/// Each port is a `button` named as the fixture says. Enter and Space on a port start a line and
/// say so, each arrow points it at a port and says which, and Enter there connects once and says
/// so, with focus on the port throughout. Escape lets go, says so, connects nothing and keeps
/// focus. Focus leaving the board lets go and says so. A port no other port takes a line from
/// starts nothing and says nothing. A port the line can't end on makes no connection. A press on a
/// port and then on a port that can take the line connects. A pointer drag from a port onto one
/// that can take it connects on its release, saying nothing before, and Escape during a drag says
/// nothing and connects nothing. The drag goes 48 points up from the source, or down when there is
/// no room, before it heads for the target, so two ports closer than the click slop still drag.
/// Every word is said assertively, and words the fixture leaves empty mean nothing is said.
///
/// The fixture shows how many connections the app made as the name of an element, and the last
/// one as the name of another. Its words come from the app's description, never from this
/// crate.
#[derive(Clone, Debug)]
pub struct ConnectPattern {
    /// The board's element.
    pub board_key: String,
    /// Every port's accessible name. Names are unique.
    pub ports: Vec<String>,
    /// A connection the app takes.
    pub works: ExpectedConnection,
    /// A port the line from [`ExpectedConnection::from`] of [`ConnectPattern::works`] can't end
    /// on. It may be that port itself.
    pub refused: String,
    /// A port no other port takes a line from.
    pub alone: String,
    /// What a reader hears for the connection that works.
    pub words: ExpectedConnectWords,
    /// Named by how many connections the app made.
    pub connections_key: String,
    /// Named by the last connection the app made, as [`ExpectedConnection::shown`] says.
    pub last_connection_key: String,
    /// A focusable control outside the board.
    pub outside_key: String,
}

/// A connection, by the names of its ports.
#[derive(Clone, Debug)]
pub struct ExpectedConnection {
    /// The port the line starts from.
    pub from: String,
    /// The port it ends on.
    pub to: String,
    /// The arrows that point a line from `from` at `to`, the last one landing there, each with
    /// what a reader hears after it.
    pub arrows: Vec<(Key, String)>,
    /// What the element at [`ConnectPattern::last_connection_key`] is named once the app makes
    /// this connection.
    pub shown: String,
}

/// The words a reader hears for each step of the connection that works. The arrows' words are in
/// [`ExpectedConnection::arrows`].
#[derive(Clone, Debug)]
pub struct ExpectedConnectWords {
    /// When a press starts the line.
    pub start: String,
    /// When the app takes the connection.
    pub connect: String,
    /// When the line ends with none.
    pub cancel: String,
}

pub(super) fn check<S: 'static>(
    rt: &mut Runtime<S>,
    p: &ConnectPattern,
) -> Result<PatternReport, PatternError> {
    let mut c = ConnectCheck::new(rt, p)?;
    c.keys()?;
    c.escape()?;
    c.focus_leaving()?;
    c.alone()?;
    c.refused()?;
    c.press_then_press()?;
    c.drag()?;
    c.run.report.result()
}

struct ConnectCheck<'a, 'p, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'p ConnectPattern,
    connections: u64,
    /// What the element at `last_connection_key` is named.
    last: String,
    /// What the announcer read last, repeat marker and all.
    heard: String,
}

impl<'a, 'p, S: 'static> ConnectCheck<'a, 'p, S> {
    fn new(rt: &'a mut Runtime<S>, p: &'p ConnectPattern) -> Result<Self, PatternError> {
        let mut run = PatternRun::new(rt);
        let mut names = p.ports.clone();
        names.sort();
        names.dedup();
        run.check("fixture: unique port names", p.ports.len(), names.len())?;
        let w = &p.works;
        for name in [&w.from, &w.to, &p.refused, &p.alone] {
            let listed = p.ports.contains(name);
            run.check(&format!("fixture: {name} is a port"), true, listed)?;
        }
        run.check(
            "fixture: an arrow to the target",
            true,
            !w.arrows.is_empty(),
        )?;
        let distinct = w.from != w.to && w.to != p.refused;
        run.check(
            "fixture: the connection's ends, and not the refused port",
            true,
            distinct,
        )?;
        let tree = run.focus("start: focus outside", &p.outside_key)?;
        let connections = run.presses("start", &tree, &p.connections_key)?;
        let last = name(&mut run, "start", &tree, &p.last_connection_key)?;
        let heard = said(&tree);
        let mut c = ConnectCheck {
            run,
            p,
            connections,
            last,
            heard,
        };
        c.expect("start", &tree)?;
        Ok(c)
    }

    /// Each port, the connections made, and that nothing new was said.
    fn expect(&mut self, step: &str, tree: &Value) -> Result<(), PatternError> {
        let board = self.run.keyed(step, tree, &self.p.board_key)?;
        for name in &self.p.ports {
            let found = all(board, |n| n["role"] == BUTTON && n["name"] == name.as_str());
            self.run.check(
                &format!("{step}: one button named {name} on the board"),
                1,
                found.len(),
            )?;
        }
        let connections = self.run.presses(step, tree, &self.p.connections_key)?;
        self.run.check(
            &format!("{step}: connections made"),
            self.connections,
            connections,
        )?;
        let last = name(&mut self.run, step, tree, &self.p.last_connection_key)?;
        self.run.check(
            &format!("{step}: the last connection"),
            self.last.as_str(),
            last.as_str(),
        )?;
        let heard = said(tree);
        self.run.check(
            &format!("{step}: nothing said"),
            self.heard.as_str(),
            heard.as_str(),
        )
    }

    /// `tree` after a step that says `words`, assertively, or nothing when they are empty, and
    /// connects `connected` more times, the last as the fixture shows it.
    fn heard(
        &mut self,
        step: &str,
        tree: &Value,
        words: &str,
        connected: u64,
    ) -> Result<(), PatternError> {
        let now = said(tree);
        if !words.is_empty() {
            let fresh = now != self.heard;
            let words_now = now.trim_end_matches('\u{200B}').to_owned();
            self.run.check(
                &format!("{step}: what a reader hears"),
                (true, words),
                (fresh, words_now.as_str()),
            )?;
            let status = all(tree, |n| n["role"] == "status" && n.get("key").is_none());
            let how = status.first().map(|n| states(n).contains(&ASSERTIVE));
            self.run
                .check(&format!("{step}: said assertively"), Some(true), how)?;
            self.heard = now;
        }
        if connected > 0 {
            let last = name(&mut self.run, step, tree, &self.p.last_connection_key)?;
            let shown = self.p.works.shown.as_str();
            self.run.check(
                &format!("{step}: the last connection"),
                shown,
                last.as_str(),
            )?;
            self.last = last;
        }
        self.connections += connected;
        self.expect(step, tree)
    }

    fn port_key(&mut self, step: &str, name: &str) -> Result<String, PatternError> {
        let tree = self.run.rt.accessibility_json();
        let board = self.run.keyed(step, &tree, &self.p.board_key)?;
        let found = all(board, |n| n["role"] == BUTTON && n["name"] == name);
        self.run
            .check(&format!("{step}: one port named {name}"), 1, found.len())?;
        Ok(found[0]["key"].as_str().unwrap_or_default().to_owned())
    }

    fn focus_port(&mut self, step: &str, name: &str) -> Result<String, PatternError> {
        let key = self.port_key(step, name)?;
        let tree = self.run.focus(step, &key)?;
        self.expect(step, &tree)?;
        Ok(key)
    }

    /// A key on the focused port `key`, after which focus stays there.
    fn key_on(&mut self, step: &str, key: &str, k: Key) -> Result<Value, PatternError> {
        let tree = self.run.key(step, k, PLAIN)?;
        self.run.focused(step, key, true)?;
        Ok(tree)
    }

    fn start(&mut self, step: &str, on: &str, k: Key) -> Result<(), PatternError> {
        let tree = self.key_on(step, on, k)?;
        let words = self.p.words.start.clone();
        self.heard(step, &tree, &words, 0)
    }

    fn keys(&mut self) -> Result<(), PatternError> {
        let w = self.p.works.clone();
        let from = self.focus_port(&format!("focus {}", w.from), &w.from)?;
        self.start(&format!("Enter on {}", w.from), &from, Key::Enter)?;
        for (arrow, words) in &w.arrows {
            let step = format!("{arrow:?} toward {}", w.to);
            let tree = self.key_on(&step, &from, arrow.clone())?;
            self.heard(&step, &tree, words, 0)?;
        }
        let step = format!("Enter on {} connects to {}", w.from, w.to);
        let tree = self.key_on(&step, &from, Key::Enter)?;
        let words = self.p.words.connect.clone();
        self.heard(&step, &tree, &words, 1)
    }

    fn escape(&mut self) -> Result<(), PatternError> {
        let w = self.p.works.clone();
        let from = self.focus_port(&format!("focus {} again", w.from), &w.from)?;
        self.start(
            &format!("Space on {}", w.from),
            &from,
            Key::Text(" ".into()),
        )?;
        for (arrow, words) in &w.arrows {
            let step = format!("{arrow:?} again");
            let tree = self.key_on(&step, &from, arrow.clone())?;
            self.heard(&step, &tree, words, 0)?;
        }
        let step = "Escape lets go";
        let tree = self.key_on(step, &from, Key::Escape)?;
        let words = self.p.words.cancel.clone();
        self.heard(step, &tree, &words, 0)?;
        let step = "Enter after Escape starts again";
        self.start(step, &from, Key::Enter)?;
        let tree = self.key_on("Escape again", &from, Key::Escape)?;
        self.heard("Escape again", &tree, &words, 0)
    }

    fn focus_leaving(&mut self) -> Result<(), PatternError> {
        let w = self.p.works.clone();
        let from = self.focus_port("focus before leaving", &w.from)?;
        self.start("Enter before leaving", &from, Key::Enter)?;
        let step = "focus leaves the board";
        let outside = self.p.outside_key.clone();
        let tree = self.run.focus(step, &outside)?;
        let words = self.p.words.cancel.clone();
        self.heard(step, &tree, &words, 0)?;
        let from = self.focus_port("focus back after leaving", &w.from)?;
        self.start("Enter after leaving starts again", &from, Key::Enter)?;
        let tree = self.key_on("Escape after leaving", &from, Key::Escape)?;
        self.heard("Escape after leaving", &tree, &words, 0)
    }

    fn alone(&mut self) -> Result<(), PatternError> {
        let alone = self.p.alone.clone();
        let key = self.focus_port(&format!("focus {alone}"), &alone)?;
        for k in [Key::Enter, Key::Text(" ".into())] {
            let step = format!("{k:?} on {alone}, which nothing takes a line from");
            let tree = self.key_on(&step, &key, k)?;
            self.expect(&step, &tree)?;
            let step = format!("{step}, then Down");
            let tree = self.key_on(&step, &key, Key::Down)?;
            self.expect(&step, &tree)?;
        }
        Ok(())
    }

    fn refused(&mut self) -> Result<(), PatternError> {
        let (w, refused) = (self.p.works.clone(), self.p.refused.clone());
        let from = self.focus_port("focus before the refused port", &w.from)?;
        self.start("Enter before the refused port", &from, Key::Enter)?;
        let key = self.port_key("the refused port", &refused)?;
        let step = format!("focus {refused}");
        let tree = self.run.focus(&step, &key)?;
        self.expect(&step, &tree)?;
        let step = format!("Enter on {refused}, which the line can't end on");
        let tree = self.run.key(&step, Key::Enter, PLAIN)?;
        let connections = self.run.presses(&step, &tree, &self.p.connections_key)?;
        self.run.check(
            &format!("{step}: connections made"),
            self.connections,
            connections,
        )?;
        let step = format!("Escape on {refused}");
        let tree = self.run.key(&step, Key::Escape, PLAIN)?;
        self.heard = said(&tree);
        self.run.focused(&step, &key, true)?;
        self.expect(&step, &tree)
    }

    fn press_then_press(&mut self) -> Result<(), PatternError> {
        let w = self.p.works.clone();
        let from = self.port_key("press then press", &w.from)?;
        let step = format!("a click on {}", w.from);
        let tree = self.run.click(&step, &from)?;
        let words = self.p.words.start.clone();
        self.heard(&step, &tree, &words, 0)?;
        let to = self.port_key(&step, &w.to)?;
        let step = format!("a click on {}", w.to);
        let tree = self.run.click(&step, &to)?;
        let words = self.p.words.connect.clone();
        self.heard(&step, &tree, &words, 1)
    }

    fn drag(&mut self) -> Result<(), PatternError> {
        let w = self.p.works.clone();
        let from = self.port_key("drag", &w.from)?;
        let to = self.port_key("drag", &w.to)?;
        let (fx, fy) = self.run.point("drag", &from)?;
        let (tx, ty) = self.run.point("drag", &to)?;
        // Out of the click slop first, so ports close together still drag.
        let (dx, dy) = (
            fx,
            if fy >= DETOUR {
                fy - DETOUR
            } else {
                fy + DETOUR
            },
        );
        for escape in [true, false] {
            let step = format!("a drag from {} to {}", w.from, w.to);
            self.run.hover_at((fx, fy));
            self.run.rt.pointer_down(fx, fy);
            self.run.rt.frame(FRAME);
            self.run.rt.pointer_move(dx, dy);
            self.run.rt.frame(FRAME);
            for i in 1..=4 {
                let t = i as f32 / 4.0;
                self.run
                    .rt
                    .pointer_move(dx + (tx - dx) * t, dy + (ty - dy) * t);
                self.run.rt.frame(FRAME);
            }
            let tree = self.run.settle(&step)?;
            self.expect(&format!("{step}, before the release"), &tree)?;
            if escape {
                let step = format!("{step}, then Escape");
                let tree = self.run.key(&step, Key::Escape, PLAIN)?;
                self.expect(&step, &tree)?;
                self.run.rt.pointer_up(tx, ty);
                self.run.rt.frame(FRAME);
                let tree = self.run.settle(&step)?;
                self.expect(&format!("{step} and a release"), &tree)?;
                continue;
            }
            self.run.rt.pointer_up(tx, ty);
            self.run.rt.frame(FRAME);
            let step = format!("{step}, released");
            let tree = self.run.settle(&step)?;
            let words = self.p.words.connect.clone();
            self.heard(&step, &tree, &words, 1)?;
        }
        Ok(())
    }
}

/// The name of the node keyed `key`, empty for none.
fn name<S: 'static>(
    run: &mut PatternRun<'_, S>,
    step: &str,
    tree: &Value,
    key: &str,
) -> Result<String, PatternError> {
    let node = run.keyed(step, tree, key)?;
    Ok(node["name"].as_str().unwrap_or_default().to_owned())
}
