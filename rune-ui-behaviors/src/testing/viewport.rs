use rune::rune_json::Value;
use rune::{Key, Runtime};

use super::overlay::{PLAIN, PatternRun};
use super::{PatternError, PatternReport, all, new_words, said, states};

const GROUP: &str = "group";
/// How far off a drawn edge may be, in points: Rune draws in single precision.
const NEAR: f32 = 0.05;

type StepResult = Result<(), PatternError>;

/// A pane onto a canvas larger than itself, by vercel's `createViewport` and its viewport
/// examples. The check zooms by `+`, `-` and `0`, reads where they draw an item, and moves focus
/// to an item out of sight.
///
/// The fixture starts at 100%, and its limits let it zoom at least from 80% to 125%. Expected
/// values come from here and vercel's source, never from `ui-behaviors`.
#[derive(Clone, Debug)]
pub struct ViewportPattern {
    /// The Tab stop right before the pane.
    pub before_key: String,
    /// The pane: a `group` named [`name`](Self::name), a Tab stop, drawn whole and unscaled.
    pub pane_key: String,
    /// The pane's accessible name, not empty.
    pub name: String,
    /// A focusable item on the canvas, wholly or partly outside the pane at the start. At 100% it
    /// fits in the pane.
    pub item_key: String,
    /// What a reader hears politely once a key zooms to 125%, to 100% and to 80%. Vercel's English
    /// is "Zoom 125%", "Zoom 100%" and "Zoom 80%".
    pub zoom_words: [String; 3],
}

pub(super) fn check<S: 'static>(
    rt: &mut Runtime<S>,
    p: &ViewportPattern,
) -> Result<PatternReport, PatternError> {
    let mut c = ViewportCheck::new(rt, p)?;
    c.keys_zoom()?;
    c.focus_reveals()?;
    c.run.report.result()
}

struct ViewportCheck<'a, 'p, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'p ViewportPattern,
    /// The item at 100%, as the start draws it.
    item: [f32; 4],
}

impl<'a, 'p, S: 'static> ViewportCheck<'a, 'p, S> {
    fn new(rt: &'a mut Runtime<S>, p: &'p ViewportPattern) -> Result<Self, PatternError> {
        let mut run = PatternRun::new(rt);
        run.check("fixture: the pane has a name", true, !p.name.is_empty())?;
        run.settle("start")?;
        let mut c = ViewportCheck {
            run,
            p,
            item: [0.0; 4],
        };
        c.item = c.drawn("start", &p.item_key)?;
        let (pane, item) = (c.drawn("start", &p.pane_key)?, c.item);
        c.run.check(
            "fixture: the item starts out of sight",
            false,
            within(item, pane),
        )?;
        c.run.focus("focus before the pane", &p.before_key)?;
        c.run.key("Tab onto the pane", Key::Tab, PLAIN)?;
        c.expect("Tab onto the pane", &p.pane_key)?;
        Ok(c)
    }

    fn drawn(&mut self, step: &str, key: &str) -> Result<[f32; 4], PatternError> {
        let rects: Vec<[f32; 4]> = (self.run.rt.elements().into_iter())
            .filter(|e| e.key.as_deref() == Some(key) && !e.exiting)
            .map(|e| e.rect)
            .collect();
        self.run
            .check(&format!("{step}: one element keyed {key}"), 1, rects.len())?;
        Ok(rects[0])
    }

    /// The pane's semantics, and focus with its ring on `focus`.
    fn expect(&mut self, step: &str, focus: &str) -> StepResult {
        let p = self.p;
        let tree = self.run.rt.accessibility_json();
        let pane = self.run.keyed(step, &tree, &p.pane_key)?;
        self.run.check(
            &format!("{step}: the pane's role and name"),
            (GROUP, p.name.as_str()),
            (
                pane["role"].as_str().unwrap_or_default(),
                pane["name"].as_str().unwrap_or_default(),
            ),
        )?;
        self.run.focused(step, focus, true)
    }

    fn keys_zoom(&mut self) -> StepResult {
        let [closer, whole, farther] = &self.p.zoom_words;
        self.zoom("+", 1.25, closer)?;
        self.zoom("0", 1.0, whole)?;
        self.zoom("-", 0.8, farther)?;
        self.zoom("0", 1.0, whole)
    }

    /// Presses `key` from 100% or back to it, and checks the words and that the item is drawn at
    /// `zoom` about the pane's center.
    fn zoom(&mut self, key: &str, zoom: f32, words: &str) -> StepResult {
        let p = self.p;
        let step = format!("{key} to {}%", (zoom * 100.0).round());
        let before = said(&self.run.rt.accessibility_json());
        let tree = self.run.key(&step, Key::Text(key.into()), PLAIN)?;
        self.run.check(
            &format!("{step}: what a reader hears"),
            Some(words.to_owned()),
            new_words(said(&tree), &before),
        )?;
        self.run.check(
            &format!("{step}: said politely"),
            true,
            said_politely(&tree),
        )?;
        let [left, top, w, h] = self.drawn(&step, &p.pane_key)?;
        let center = [left + w / 2.0, top + h / 2.0];
        let [x, y, w, h] = self.item;
        let expected = [
            center[0] + (x - center[0]) * zoom,
            center[1] + (y - center[1]) * zoom,
            w * zoom,
            h * zoom,
        ];
        let item = self.drawn(&step, &p.item_key)?;
        self.run.check(
            &format!("{step}: {item:?} is the item at {zoom} about the center, {expected:?}"),
            true,
            item.iter().zip(expected).all(|(a, b)| (a - b).abs() < NEAR),
        )?;
        self.expect(&step, &p.pane_key)
    }

    fn focus_reveals(&mut self) -> StepResult {
        let p = self.p;
        let step = "keyboard focus on the item out of sight";
        let before = said(&self.run.rt.accessibility_json());
        let tree = self.run.focus(step, &p.item_key)?;
        self.expect(step, &p.item_key)?;
        let (item, pane) = (
            self.drawn(step, &p.item_key)?,
            self.drawn(step, &p.pane_key)?,
        );
        self.run.check(
            &format!("{step}: {item:?} is whole inside the pane, {pane:?}"),
            true,
            within(item, pane),
        )?;
        let visible = (self.run.rt.elements().into_iter())
            .find(|e| e.key.as_deref() == Some(&p.item_key) && !e.exiting)
            .map(|e| e.visible);
        self.run.check(
            &format!("{step}: no clip hides any of {item:?}, {visible:?} shows"),
            true,
            visible.is_some_and(|visible| within(item, visible)),
        )?;
        self.run.check(
            &format!("{step}: a reader hears no zoom"),
            None,
            new_words(said(&tree), &before),
        )
    }
}

fn within(item: [f32; 4], pane: [f32; 4]) -> bool {
    (0..2).all(|axis| {
        item[axis] >= pane[axis] - NEAR
            && item[axis] + item[axis + 2] <= pane[axis] + pane[axis + 2] + NEAR
    })
}

fn said_politely(tree: &Value) -> bool {
    all(tree, |n| n["role"] == "status" && n.get("key").is_none())
        .first()
        .is_some_and(|n| states(n).contains(&"live-polite"))
}
