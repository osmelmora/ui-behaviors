use rune::rune_a11y::Action as Ak;
use rune::rune_json::Value;
use rune::{Key, KeyEvent, Mods, PhysicalInput, Runtime};
use ui_behaviors::resize::Handle;

use super::moving::{js_number, js_round, said_assertively};
use super::overlay::{PLAIN, PatternRun, SHIFT};
use super::{FRAME, PatternError, PatternReport, actions, all, new_words, said, states};

const GROUP: &str = "group";
const BUTTON: &str = "button";

const ALT: Mods = Mods { alt: true, ..PLAIN };
const CMD: Mods = Mods { cmd: true, ..PLAIN };
const CTRL: Mods = Mods {
    ctrl: true,
    ..PLAIN
};

const EIGHT: [Handle; 8] = [
    Handle::NorthWest,
    Handle::North,
    Handle::NorthEast,
    Handle::East,
    Handle::SouthEast,
    Handle::South,
    Handle::SouthWest,
    Handle::West,
];

/// Boxes resized by handles on their edges and corners, between two focusable sentinels, by
/// vercel's `createResize` and `resizeBox` and its `resize`, `resize ratio` and `resize windows`
/// docs specs. The check drives the arrows on every handle, Move handles included, Home, End,
/// Page Up and Page Down on every handle, a pointer drag of handles and boxes, and an assistive
/// Click, and reads what a
/// reader hears after each, said assertively in vercel's English ("Frame resized to 176 by
/// 116.", "Frame moved to 72, 40.").
///
/// The fixture shows the boxes the app holds in the tree, as the name of an element. Only a
/// change the app takes changes them. The app takes every change while its refusal is off
/// ([`refuse_key`](Self::refuse_key)).
#[derive(Clone, Debug)]
pub struct ResizePattern {
    /// The area: a `group` named [`name`](Self::name), whose top left corner is where an x and y
    /// of 0 place a box.
    pub area_key: String,
    /// The area's accessible name.
    pub name: String,
    /// A focusable control before the area, in tree order.
    pub before_key: String,
    /// The focusable control after the area, where Tab out of the last handle lands.
    pub after_key: String,
    /// The boxes in the area's order. The first is enabled, has all eight edges and corners
    /// and no aspect, and its greatest width is under the room its bounds leave to its right,
    /// while its greatest height, if any, is over the room they leave below it. Another enabled
    /// box has an aspect, a corner handle and an edge handle, and a third box is disabled with
    /// a handle. Names are unique, and no box or handle covers another's, but for a box's Move
    /// handle, which its other handles cover.
    pub boxes: Vec<ExpectedResizeBox>,
    /// The grid a dropped box lands on, and how far an arrow moves an edge. Above 0.
    pub step: f64,
    /// How far Shift with an arrow moves an edge. Above 0.
    pub large_step: f64,
    /// A press on a box drags it whole, with vercel's `move` handle.
    pub movable: bool,
    /// Named by the boxes the app holds, in the area's order, joined by `"; "`: each box's name,
    /// a space, its x and y joined by `", "`, another `", "`, then its width, `" by "` and its
    /// height, each as Rust prints an `f64`, as in `"Frame 68, 40, 136 by 96"`.
    pub boxes_key: String,
    /// A control, outside the Tab order between [`before_key`](Self::before_key) and
    /// [`after_key`](Self::after_key), whose assistive Click turns on the app's refusal of every
    /// change, and a second Click turns it off.
    pub refuse_key: String,
    /// A control, outside that Tab order, whose assistive Click draws the area
    /// [`zoom`](Self::zoom) times its size from its top left corner at once and passes that as
    /// the resize's scale, and a second Click draws it at its size again.
    pub zoom_key: String,
    /// The scale [`zoom_key`](Self::zoom_key) sets. Above 0 and not 1.
    pub zoom: f64,
}

/// One box as the user should meet it.
#[derive(Clone, Debug)]
pub struct ExpectedResizeBox {
    /// The box, a `group` inside the area named [`name`](Self::name).
    pub key: String,
    /// The box's accessible name.
    pub name: String,
    /// Where the app holds it at the start, as `(x, y, width, height)`, inside its bounds.
    pub rect: (f64, f64, f64, f64),
    /// `false` for a box that reads as disabled and that no key or drag changes.
    pub enabled: bool,
    /// Its handles in Tab order, each a `button` inside the box. Where
    /// [`movable`](ResizePattern::movable) is set, [`Handle::Move`] may come first: a Move handle
    /// that fills the box and takes a press on it, whose arrows and drag move the box whole.
    pub handles: Vec<ExpectedResizeHandle>,
    /// The area it stays inside, as `[left, top, right, bottom]`.
    pub bounds: [f64; 4],
    /// Its least width and height.
    pub min: (f64, f64),
    /// Its greatest width and height, if any.
    pub max: Option<(f64, f64)>,
    /// The width over height it keeps, if any.
    pub aspect: Option<f64>,
}

/// One handle as the user should meet it.
#[derive(Clone, Debug)]
pub struct ExpectedResizeHandle {
    /// The handle, a `button` and a Tab stop, whose middle sits on the corner, or on the middle
    /// of the edge, it drags. A Move handle fills its box.
    pub key: String,
    /// Its accessible name.
    pub name: String,
    /// The edge or corner it drags.
    pub handle: Handle,
}

type Rect4 = [f64; 4];

pub(super) fn check<S: 'static>(
    rt: &mut Runtime<S>,
    p: &ResizePattern,
) -> Result<PatternReport, PatternError> {
    let mut c = ResizeCheck::new(rt, p)?;
    c.expect("start", None)?;
    c.tab_order()?;
    c.arrows()?;
    c.limits()?;
    c.move_keys()?;
    c.disabled()?;
    c.assistive_click()?;
    c.drags()?;
    c.under_threshold()?;
    c.drag_cancelled()?;
    c.shift_drag()?;
    c.move_drag()?;
    c.zoomed_drag()?;
    c.refused()?;
    c.size_keys()?;
    c.run.report.result()
}

struct Sides {
    west: bool,
    east: bool,
    north: bool,
    south: bool,
}

impl Sides {
    fn across(&self) -> bool {
        self.west || self.east
    }

    fn along(&self) -> bool {
        self.north || self.south
    }

    fn corner(&self) -> bool {
        self.across() && self.along()
    }

    fn edge(&self) -> bool {
        self.across() != self.along()
    }
}

fn sides(handle: Handle) -> Sides {
    let (west, east, north, south) = match handle {
        Handle::NorthWest => (true, false, true, false),
        Handle::North => (false, false, true, false),
        Handle::NorthEast => (false, true, true, false),
        Handle::East => (false, true, false, false),
        Handle::SouthEast => (false, true, false, true),
        Handle::South => (false, false, false, true),
        Handle::SouthWest => (true, false, false, true),
        Handle::West => (true, false, false, false),
        Handle::Move => (false, false, false, false),
    };
    Sides {
        west,
        east,
        north,
        south,
    }
}

struct SizeFractions {
    of_width: f32,
    of_height: f32,
}

fn middle_of(handle: Handle) -> SizeFractions {
    let sides = sides(handle);
    let fraction = |start: bool, end: bool| match (start, end) {
        (true, _) => 0.0,
        (_, true) => 1.0,
        _ => 0.5,
    };
    SizeFractions {
        of_width: fraction(sides.west, sides.east),
        of_height: fraction(sides.north, sides.south),
    }
}

fn takes(handle: Handle, key: &Key) -> bool {
    let sides = sides(handle);
    let (across, along) = (sides.across(), sides.along());
    match key {
        Key::Left | Key::Right => across || !along,
        Key::Up | Key::Down => along || !across,
        _ => false,
    }
}

fn arrow(key: &Key) -> (f64, f64) {
    match key {
        Key::Up => (0.0, -1.0),
        Key::Down => (0.0, 1.0),
        Key::Left => (-1.0, 0.0),
        Key::Right => (1.0, 0.0),
        _ => (0.0, 0.0),
    }
}

/// How far Home, End, Page Up or Page Down moves an edge handle's edges, as vercel's `sizeKey`:
/// Home and End by an infinite offset toward the least and the greatest size, the Page keys by the
/// large step, up and down on the top and bottom edges, out and in on the side edges. `None` on a
/// corner, and for any other key.
fn size_key(key: &Key, handle: Handle, large_step: f64) -> Option<(f64, f64)> {
    let amount = match key {
        Key::Home => f64::NEG_INFINITY,
        Key::End => f64::INFINITY,
        Key::PageUp => 1.0,
        Key::PageDown => -1.0,
        _ => return None,
    };
    let vertical = matches!(handle, Handle::North | Handle::South);
    if !vertical && !matches!(handle, Handle::East | Handle::West) {
        return None;
    }
    let by = match amount.is_finite() {
        true if vertical => -amount * large_step,
        true if handle == Handle::East => amount * large_step,
        true => -amount * large_step,
        false if matches!(handle, Handle::South | Handle::East) => amount,
        false => -amount,
    };
    Some(if vertical { (0.0, by) } else { (by, 0.0) })
}

fn clamp_greatest_wins(v: f64, least: f64, greatest: f64) -> f64 {
    v.max(least).min(greatest)
}

fn vercel_resize_box(
    from: Rect4,
    handle: Handle,
    (dx, dy): (f64, f64),
    b: &ExpectedResizeBox,
    ratio: Option<f64>,
) -> Rect4 {
    let [left, top, right, bottom] = b.bounds;
    let [fx, fy, fw, fh] = from;
    if handle == Handle::Move {
        let x = clamp_greatest_wins(fx + dx, left, left.max(right - fw));
        let y = clamp_greatest_wins(fy + dy, top, top.max(bottom - fh));
        return [x, y, fw, fh];
    }
    let (min_w, min_h) = b.min;
    let (max_w, max_h) = b.max.unwrap_or((f64::INFINITY, f64::INFINITY));
    let Sides {
        west,
        east,
        north,
        south,
    } = sides(handle);
    let anchor_x = if west { fx + fw } else { fx };
    let anchor_y = if north { fy + fh } else { fy };
    let room_x = max_w.min(if west {
        anchor_x - left
    } else {
        right - anchor_x
    });
    let room_y = max_h.min(if north {
        anchor_y - top
    } else {
        bottom - anchor_y
    });
    let mut w = if west {
        fw - dx
    } else if east {
        fw + dx
    } else {
        fw
    };
    let mut h = if north {
        fh - dy
    } else if south {
        fh + dy
    } else {
        fh
    };
    match ratio {
        Some(r) => {
            let width_leads = match (west || east, north || south) {
                (true, true) => (w / fw - 1.0).abs() >= (h / fh - 1.0).abs(),
                (across, _) => across,
            };
            if !width_leads {
                w = h * r;
            }
            let (mx, my) = (fx + fw / 2.0, fy + fh / 2.0);
            let fit_y = match north || south {
                true => room_y,
                false => 2.0 * (my - top).min(bottom - my).min(max_h / 2.0),
            };
            let fit_x = match west || east {
                true => room_x,
                false => 2.0 * (mx - left).min(right - mx).min(max_w / 2.0),
            };
            w = clamp_greatest_wins(w, min_w.max(min_h * r), fit_x.min(fit_y * r));
            h = w / r;
        }
        None => {
            w = clamp_greatest_wins(w, min_w, min_w.max(room_x));
            h = clamp_greatest_wins(h, min_h, min_h.max(room_y));
        }
    }
    let x = if west {
        anchor_x - w
    } else if east {
        anchor_x
    } else {
        fx + (fw - w) / 2.0
    };
    let y = if north {
        anchor_y - h
    } else if south {
        anchor_y
    } else {
        fy + (fh - h) / 2.0
    };
    [x, y, w, h]
}

fn heard(name: &str, handle: Handle, [x, y, w, h]: Rect4) -> String {
    match handle {
        Handle::Move => format!("{name} moved to {}, {}.", js_number(x), js_number(y)),
        _ => format!("{name} resized to {} by {}.", js_number(w), js_number(h)),
    }
}

fn half(v: f32) -> f32 {
    (v * 2.0).round() / 2.0
}

#[derive(Clone, Copy)]
enum Ring {
    Shown,
    Hidden,
}

struct Focus {
    key: String,
    ring: Ring,
}

struct DraggedBoxDraft {
    at: usize,
    rect: Rect4,
}

struct ResizeCheck<'a, 'p, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'p ResizePattern,
    rects: Vec<Rect4>,
    scale: f64,
    refusing: bool,
    draft: Option<DraggedBoxDraft>,
    focus: Option<Focus>,
    heard: String,
}

impl<'a, 'p, S: 'static> ResizeCheck<'a, 'p, S> {
    fn new(rt: &'a mut Runtime<S>, p: &'p ResizePattern) -> Result<Self, PatternError> {
        let mut run = PatternRun::new(rt);
        let mut names: Vec<_> = p.boxes.iter().map(|b| &b.name).collect();
        names.sort();
        names.dedup();
        run.check("fixture: unique box names", p.boxes.len(), names.len())?;
        let first = p.boxes.first();
        let all_eight = first.is_some_and(|b| {
            EIGHT
                .iter()
                .all(|h| b.handles.iter().any(|g| g.handle == *h))
        });
        let first_fits = first.is_some_and(|b| {
            let (x, y, _, h) = b.rect;
            let [_, _, right, bottom] = b.bounds;
            let max = b.max.unwrap_or((f64::INFINITY, f64::INFINITY));
            b.enabled && b.aspect.is_none() && max.0 < right - x && max.1 > bottom - y && h > 0.0
        });
        run.check(
            "fixture: the first box enabled with all eight handles, no aspect, a greatest width \
             under the room right of it and a greatest height over the room below it",
            true,
            all_eight && first_fits,
        )?;
        let ratio = p.boxes.iter().any(is_ratio_box);
        let locked = p.boxes.iter().any(is_locked_box);
        let moves_first = p.boxes.iter().all(|b| {
            let moves = b
                .handles
                .iter()
                .filter(|h| h.handle == Handle::Move)
                .count();
            moves == 0 || (p.movable && moves == 1 && b.handles[0].handle == Handle::Move)
        });
        run.check(
            "fixture: an enabled box with an aspect, a corner and an edge, a disabled box with a \
             handle, and a Move handle only first and only on movable boxes",
            true,
            ratio && locked && moves_first,
        )?;
        let positive = [p.step, p.large_step, p.zoom].iter().all(|v| *v > 0.0);
        run.check(
            "fixture: a step, a large step and a zoom above 0, the zoom not 1",
            true,
            positive && p.zoom != 1.0,
        )?;
        let tree = run.settle("start")?;
        let heard = said(&tree);
        Ok(ResizeCheck {
            run,
            p,
            rects: (p.boxes.iter())
                .map(|b| [b.rect.0, b.rect.1, b.rect.2, b.rect.3])
                .collect(),
            scale: 1.0,
            refusing: false,
            draft: None,
            focus: None,
            heard,
        })
    }

    fn ratio_box(&self) -> usize {
        (self.p.boxes.iter())
            .position(is_ratio_box)
            .unwrap_or_default()
    }

    fn locked_box(&self) -> usize {
        (self.p.boxes.iter())
            .position(is_locked_box)
            .unwrap_or_default()
    }

    fn handle_at(&self, at: usize, handle: Handle) -> Option<usize> {
        self.p.boxes[at]
            .handles
            .iter()
            .position(|h| h.handle == handle)
    }

    fn ratio_of(&self, at: usize, shift: bool) -> Option<f64> {
        let [_, _, w, h] = self.rects[at];
        match (self.p.boxes[at].aspect, shift) {
            (Some(r), _) => Some(r),
            (None, true) => Some(w / h),
            (None, false) => None,
        }
    }

    fn changed(&mut self, at: usize, handle: Handle, to: Rect4) -> Option<String> {
        if to == self.rects[at] || self.refusing {
            return None;
        }
        self.rects[at] = to;
        Some(heard(&self.p.boxes[at].name, handle, to))
    }

    fn focus_on(&mut self, key: Option<&str>, ring: Ring) {
        self.focus = key.map(|key| Focus {
            key: key.to_owned(),
            ring,
        });
    }

    fn expect(&mut self, step: &str, heard: Option<String>) -> Result<(), PatternError> {
        let tree = self.run.settle(step)?;
        self.parts(step, &tree)?;
        self.places(step)?;
        self.held(step, &tree)?;
        let now = said(&tree);
        let words = new_words(now.clone(), &self.heard);
        let read = words.map(|words| (words, said_assertively(&tree)));
        self.run.check(
            &format!("{step}: what a reader hears, and whether assertively"),
            heard.map(|words| (words, true)),
            read,
        )?;
        self.heard = now;
        match &self.focus {
            Some(focus) => self
                .run
                .focused(step, &focus.key, matches!(focus.ring, Ring::Shown)),
            None => self.run.nothing_focused(step),
        }
    }

    fn parts(&mut self, step: &str, tree: &Value) -> Result<(), PatternError> {
        let area = self.run.keyed(step, tree, &self.p.area_key)?;
        let read = (area["role"].as_str(), area["name"].as_str());
        self.run.check(
            &format!("{step}: the area's role and name"),
            (Some(GROUP), Some(self.p.name.as_str())),
            read,
        )?;
        let keys: Vec<&str> = self.p.boxes.iter().map(|b| b.key.as_str()).collect();
        let boxes = all(area, |n| {
            n["key"].as_str().is_some_and(|k| keys.contains(&k))
        });
        let read: Vec<(&str, &str, &str, bool)> = (boxes.iter())
            .map(|b| {
                let text = |field: &str| b[field].as_str().unwrap_or_default();
                (
                    text("key"),
                    text("role"),
                    text("name"),
                    states(b).contains(&"disabled"),
                )
            })
            .collect();
        let expected: Vec<(&str, &str, &str, bool)> = (self.p.boxes.iter())
            .map(|b| (b.key.as_str(), GROUP, b.name.as_str(), !b.enabled))
            .collect();
        self.run.check(
            &format!("{step}: each box in the area, its role, name and disabled state"),
            expected,
            read,
        )?;
        for (b, node) in self.p.boxes.iter().zip(boxes) {
            let keys: Vec<&str> = b.handles.iter().map(|h| h.key.as_str()).collect();
            let found = all(node, |n| {
                n["key"].as_str().is_some_and(|k| keys.contains(&k))
            });
            let read: Vec<(&str, &str, &str, bool, bool, bool)> = (found.iter())
                .map(|h| {
                    let text = |field: &str| h[field].as_str().unwrap_or_default();
                    let acts = actions(h);
                    (
                        text("key"),
                        text("role"),
                        text("name"),
                        states(h).contains(&"disabled"),
                        acts.contains(&"focus"),
                        acts.contains(&"click"),
                    )
                })
                .collect();
            let expected: Vec<(&str, &str, &str, bool, bool, bool)> = (b.handles.iter())
                .map(|h| {
                    (
                        h.key.as_str(),
                        BUTTON,
                        h.name.as_str(),
                        !b.enabled,
                        true,
                        false,
                    )
                })
                .collect();
            self.run.check(
                &format!(
                    "{step}: each handle in {}, its role, name, disabled state, Tab stop and no \
                     click",
                    b.name
                ),
                expected,
                read,
            )?;
        }
        Ok(())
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

    fn drawn(&self, at: usize) -> Rect4 {
        match &self.draft {
            Some(draft) if draft.at == at => draft.rect,
            _ => self.rects[at],
        }
    }

    fn places(&mut self, step: &str) -> Result<(), PatternError> {
        let area_key = self.p.area_key.clone();
        let [ox, oy, _, _] = self.rect(step, &area_key)?;
        let s = self.scale;
        for at in 0..self.p.boxes.len() {
            let b = &self.p.boxes[at];
            let (key, name, handles) = (b.key.clone(), b.name.clone(), b.handles.clone());
            let [x, y, w, h] = self.drawn(at);
            let expected = [
                ox + (x * s) as f32,
                oy + (y * s) as f32,
                (w * s) as f32,
                (h * s) as f32,
            ];
            let drawn = self.rect(step, &key)?;
            self.run.check(
                &format!("{step}: {name} drawn where the app holds it, or where a drag shows it"),
                expected.map(half),
                drawn.map(half),
            )?;
            let [bx, by, bw, bh] = drawn;
            for handle in handles {
                let middle = middle_of(handle.handle);
                let [hx, hy, hw, hh] = self.rect(step, &handle.key)?;
                if handle.handle == Handle::Move {
                    self.run.check(
                        &format!("{step}: {} fills {name}", handle.name),
                        drawn.map(half),
                        [hx, hy, hw, hh].map(half),
                    )?;
                    continue;
                }
                self.run.check(
                    &format!(
                        "{step}: {} sits on its edge or corner of {name}",
                        handle.name
                    ),
                    (
                        half(bx + bw * middle.of_width),
                        half(by + bh * middle.of_height),
                    ),
                    (half(hx + hw / 2.0), half(hy + hh / 2.0)),
                )?;
            }
        }
        Ok(())
    }

    fn held(&mut self, step: &str, tree: &Value) -> Result<(), PatternError> {
        let node = self.run.keyed(step, tree, &self.p.boxes_key)?;
        let read = node["name"].as_str().unwrap_or_default().to_owned();
        let expected: Vec<String> = (self.p.boxes.iter().zip(&self.rects))
            .map(|(b, [x, y, w, h])| format!("{} {x}, {y}, {w} by {h}", b.name))
            .collect();
        self.run.check(
            &format!("{step}: the boxes the app holds"),
            expected.join("; "),
            read,
        )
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

    fn arrow_on(
        &mut self,
        at: usize,
        handle: usize,
        key: Key,
        mods: Mods,
    ) -> Result<(), PatternError> {
        let p = self.p;
        let b = &p.boxes[at];
        let h = &b.handles[handle];
        let which = h.handle;
        let step = format!("{:?}{} on {} of {}", key, words_for(mods), h.name, b.name);
        let held = mods.alt || mods.cmd || mods.ctrl;
        let heard = match (b.enabled && !held && takes(which, &key), mods.shift) {
            (false, _) => None,
            (true, shift) => {
                let by = if shift {
                    self.p.large_step
                } else {
                    self.p.step
                };
                let (dx, dy) = arrow(&key);
                let ratio = self.ratio_of(at, false);
                let to = vercel_resize_box(self.rects[at], which, (dx * by, dy * by), b, ratio);
                self.changed(at, which, to)
            }
        };
        self.key_with(&step, key, mods, heard)
    }

    fn size_key_on(&mut self, at: usize, handle: usize, key: Key) -> Result<(), PatternError> {
        let p = self.p;
        let b = &p.boxes[at];
        let h = &b.handles[handle];
        let step = format!("{:?} on {} of {}", key, h.name, b.name);
        let heard = match size_key(&key, h.handle, p.large_step) {
            Some(by) if b.enabled => {
                let to = vercel_resize_box(self.rects[at], h.handle, by, b, b.aspect);
                match to.iter().all(|v| v.is_finite()) {
                    true => self.changed(at, h.handle, to),
                    false => None,
                }
            }
            _ => None,
        };
        self.key_with(&step, key, PLAIN, heard)
    }

    fn focus_handle(&mut self, at: usize, handle: usize) -> Result<(), PatternError> {
        let p = self.p;
        let h = &p.boxes[at].handles[handle];
        let step = format!("focus {} of {}", h.name, p.boxes[at].name);
        let key = h.key.clone();
        self.run.focus(&step, &key)?;
        self.focus_on(Some(&key), Ring::Shown);
        self.expect(&step, None)
    }

    fn tab_order(&mut self) -> Result<(), PatternError> {
        let before = self.p.before_key.clone();
        self.run
            .focus("focus the control before the area", &before)?;
        self.focus_on(Some(&before), Ring::Shown);
        self.expect("focus the control before the area", None)?;
        let stops: Vec<(String, String)> = (self.p.boxes.iter())
            .flat_map(|b| {
                b.handles
                    .iter()
                    .map(move |h| (h.key.clone(), format!("{} of {}", h.name, b.name)))
            })
            .collect();
        for (key, name) in &stops {
            self.focus_on(Some(key), Ring::Shown);
            self.key_with(&format!("Tab onto {name}"), Key::Tab, PLAIN, None)?;
        }
        let after = self.p.after_key.clone();
        self.focus_on(Some(&after), Ring::Shown);
        self.key_with("Tab past the last handle", Key::Tab, PLAIN, None)?;
        for (key, name) in stops.iter().rev() {
            self.focus_on(Some(key), Ring::Shown);
            self.key_with(
                &format!("Shift-Tab back onto {name}"),
                Key::Tab,
                SHIFT,
                None,
            )?;
        }
        Ok(())
    }

    fn arrows(&mut self) -> Result<(), PatternError> {
        for at in 0..self.p.boxes.len() {
            let b = &self.p.boxes[at];
            if !b.enabled || b.handles.is_empty() {
                continue;
            }
            for handle in 0..b.handles.len() {
                self.focus_handle(at, handle)?;
                for key in [Key::Right, Key::Down, Key::Left, Key::Up] {
                    self.arrow_on(at, handle, key, PLAIN)?;
                }
            }
            let corner = (self.p.boxes[at].handles.iter())
                .position(|h| sides(h.handle).corner())
                .unwrap_or_default();
            self.focus_handle(at, corner)?;
            for key in [Key::Left, Key::Up, Key::Right, Key::Down] {
                self.arrow_on(at, corner, key, SHIFT)?;
            }
            for mods in [ALT, CMD, CTRL] {
                self.arrow_on(at, corner, Key::Right, mods)?;
            }
        }
        Ok(())
    }

    /// Home, End and the Page keys on every handle: an edge of an enabled box takes them, and a
    /// corner and a disabled box's handle change nothing. Last, since the box ends at a limit.
    fn size_keys(&mut self) -> Result<(), PatternError> {
        for at in 0..self.p.boxes.len() {
            for handle in 0..self.p.boxes[at].handles.len() {
                self.focus_handle(at, handle)?;
                for key in [
                    Key::PageUp,
                    Key::PageDown,
                    Key::Home,
                    Key::End,
                    Key::PageDown,
                ] {
                    self.size_key_on(at, handle, key)?;
                }
                let which = self.p.boxes[at].handles[handle].handle;
                if sides(which).edge() {
                    for mods in [ALT, CMD, CTRL] {
                        let step = format!("Home{} on an edge changes nothing", words_for(mods));
                        self.key_with(&step, Key::Home, mods, None)?;
                    }
                }
            }
        }
        Ok(())
    }

    fn until_still(&mut self, at: usize, handle: usize, key: Key) -> Result<(), PatternError> {
        let b = &self.p.boxes[at];
        let (max_w, _) = b.max.unwrap_or((f64::INFINITY, f64::INFINITY));
        let [_, y, _, _] = self.rects[at];
        let [left, top, right, bottom] = b.bounds;
        let span = max_w.max(bottom - y).max(right - left).max(bottom - top);
        let presses = ((span / self.p.large_step).ceil() as usize).saturating_add(2);
        for _ in 0..presses {
            let before = self.rects[at];
            self.arrow_on(at, handle, key.clone(), SHIFT)?;
            if self.rects[at] == before {
                return Ok(());
            }
        }
        self.run.check(
            &format!("Shift with {key:?} stops changing the box within {presses} presses"),
            true,
            false,
        )
    }

    fn limits(&mut self) -> Result<(), PatternError> {
        let corner = self.handle_at(0, Handle::SouthEast).unwrap_or_default();
        self.focus_handle(0, corner)?;
        let b = self.p.boxes[0].clone();
        let (max_w, _) = b.max.unwrap_or((f64::INFINITY, f64::INFINITY));
        self.until_still(0, corner, Key::Right)?;
        self.run.check(
            "Shift and Right stop at the greatest width",
            max_w,
            self.rects[0][2],
        )?;
        self.until_still(0, corner, Key::Down)?;
        let [_, y, _, h] = self.rects[0];
        self.run
            .check("Shift and Down stop at the bounds", b.bounds[3], y + h)?;
        self.until_still(0, corner, Key::Left)?;
        self.run.check(
            "Shift and Left stop at the least width",
            b.min.0,
            self.rects[0][2],
        )?;
        self.until_still(0, corner, Key::Up)?;
        self.run.check(
            "Shift and Up stop at the least height",
            b.min.1,
            self.rects[0][3],
        )?;
        for key in [Key::Right, Key::Down, Key::Right, Key::Down] {
            self.arrow_on(0, corner, key, SHIFT)?;
        }
        Ok(())
    }

    /// Shift with each arrow on a Move handle until the box stops: at its bounds, its size kept.
    fn move_keys(&mut self) -> Result<(), PatternError> {
        for at in 0..self.p.boxes.len() {
            let b = self.p.boxes[at].clone();
            let Some(mover) = self.handle_at(at, Handle::Move).filter(|_| b.enabled) else {
                continue;
            };
            self.focus_handle(at, mover)?;
            let [left, top, right, bottom] = b.bounds;
            let [_, _, w, h] = self.rects[at];
            for (keys, corner, to) in [
                ([Key::Left, Key::Up], "top left", [left, top, w, h]),
                (
                    [Key::Right, Key::Down],
                    "bottom right",
                    [right - w, bottom - h, w, h],
                ),
            ] {
                for key in keys {
                    self.until_still(at, mover, key)?;
                }
                self.run.check(
                    &format!(
                        "Shift and the arrows move {} to its bounds' {corner} corner, its size \
                         kept",
                        b.name
                    ),
                    to,
                    self.rects[at],
                )?;
            }
        }
        Ok(())
    }

    fn disabled(&mut self) -> Result<(), PatternError> {
        let at = self.locked_box();
        for handle in 0..self.p.boxes[at].handles.len() {
            self.focus_handle(at, handle)?;
            for key in [Key::Right, Key::Down] {
                self.arrow_on(at, handle, key, PLAIN)?;
            }
        }
        let name = self.p.boxes[at].name.clone();
        let grip = self.uncovered_point(&format!("press a handle of {name}"), at, Some(0))?;
        self.press(&format!("press a handle of {name}"), grip, at, Some(0))?;
        let to = (grip.0 + 30.0, grip.1 + 20.0);
        self.pointer_to(to);
        self.expect(&format!("a drag of {name}'s handle changes nothing"), None)?;
        self.release(to);
        self.expect("its release changes nothing", None)?;
        if !self.p.movable || self.handle_at(at, Handle::Move).is_some() {
            return Ok(());
        }
        let grip = self.uncovered_point(&format!("press {name}"), at, None)?;
        self.press(&format!("press {name}"), grip, at, None)?;
        let to = (grip.0 + 30.0, grip.1 + 20.0);
        self.pointer_to(to);
        self.expect(&format!("a drag of {name} moves nothing"), None)?;
        self.release(to);
        self.expect("its release moves nothing", None)
    }

    fn assistive_click(&mut self) -> Result<(), PatternError> {
        let handles: Vec<(String, String)> = (self.p.boxes.iter())
            .flat_map(|b| {
                b.handles
                    .iter()
                    .map(move |h| (h.key.clone(), format!("{} of {}", h.name, b.name)))
            })
            .collect();
        for (key, name) in handles {
            let done = self.run.rt.accessibility_action(&key, Ak::Click, None);
            let step = format!("an assistive Click on {name} does nothing");
            self.run
                .check(&format!("{step}: whether {key} takes it"), false, done)?;
            self.run.rt.frame(FRAME);
            self.expect(&step, None)?;
        }
        Ok(())
    }

    fn ax_click(&mut self, step: &str, key: &str) -> Result<(), PatternError> {
        let done = self.run.rt.accessibility_action(key, Ak::Click, None);
        self.run
            .check(&format!("{step}: whether {key} takes it"), true, done)?;
        self.run.rt.frame(FRAME);
        self.expect(step, None)
    }

    fn uncovered_point(
        &mut self,
        step: &str,
        at: usize,
        handle: Option<usize>,
    ) -> Result<(f32, f32), PatternError> {
        let p = self.p;
        let target = match handle {
            Some(h) => p.boxes[at].handles[h].key.clone(),
            None => p.boxes[at].key.clone(),
        };
        let [x, y, w, h] = self.rect(step, &target)?;
        let mut over = Vec::new();
        for (i, b) in p.boxes.iter().enumerate() {
            for g in &b.handles {
                let under = i == at && g.handle == Handle::Move && handle.is_some();
                if g.key != target && !under {
                    over.push(self.rect(step, &g.key)?);
                }
            }
            if i > at {
                over.push(self.rect(step, &b.key)?);
            }
        }
        let free = |(px, py): (f32, f32)| {
            (over.iter())
                .all(|&[ox, oy, ow, oh]| px < ox || px > ox + ow || py < oy || py > oy + oh)
        };
        let grid = (0..5).flat_map(|i| (0..5).map(move |j| (i, j)));
        let points = grid.map(|(i, j)| {
            let t = |k: i32, size: f32| 1.0 + (size - 2.0) * k as f32 / 4.0;
            (x + t(i, w), y + t(j, h))
        });
        let found = std::iter::once((x + w / 2.0, y + h / 2.0))
            .chain(points)
            .find(|&p| free(p));
        self.run.check(
            &format!("fixture: {step}: a point on {target} that nothing else covers"),
            true,
            found.is_some(),
        )?;
        Ok(found.unwrap_or_default())
    }

    fn press(
        &mut self,
        step: &str,
        at: (f32, f32),
        on: usize,
        handle: Option<usize>,
    ) -> Result<(), PatternError> {
        self.run.rt.pointer_move(at.0, at.1);
        self.run.rt.pointer_down(at.0, at.1);
        self.run.rt.frame(FRAME);
        let key = handle.map(|h| self.p.boxes[on].handles[h].key.clone());
        self.focus_on(key.as_deref(), Ring::Hidden);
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

    fn which(&self, at: usize, handle: Option<usize>) -> Handle {
        handle.map_or(Handle::Move, |h| self.p.boxes[at].handles[h].handle)
    }

    fn dropped(&self, at: usize, handle: Option<usize>, by: (f64, f64), shift: bool) -> Rect4 {
        let b = &self.p.boxes[at];
        let ratio = self.ratio_of(at, shift);
        let by = (by.0 / self.scale, by.1 / self.scale);
        let draft = vercel_resize_box(self.rects[at], self.which(at, handle), by, b, ratio);
        draft.map(|v| js_round(v / self.p.step) * self.p.step)
    }

    fn travel(&self, at: usize, handle: Option<usize>, shift: bool) -> (f32, f32) {
        let ways = [(30.0, 20.0), (-30.0, -20.0), (30.0, -20.0), (-30.0, 20.0)];
        let changes = |&(x, y): &(f32, f32)| {
            self.dropped(at, handle, (f64::from(x), f64::from(y)), shift) != self.rects[at]
        };
        ways.into_iter().find(changes).unwrap_or(ways[0])
    }

    fn drag_by(
        &mut self,
        name: &str,
        at: usize,
        handle: Option<usize>,
        travel: (f32, f32),
        shift: bool,
    ) -> Result<(f32, f32), PatternError> {
        let grip = self.uncovered_point(&format!("press {name}"), at, handle)?;
        self.press(&format!("press {name}"), grip, at, handle)?;
        if shift {
            let held = Mods {
                shift: true,
                ..PLAIN
            };
            self.run.rt.physical_input(PhysicalInput::Modifiers(held));
        }
        let b = &self.p.boxes[at];
        let ratio = self.ratio_of(at, shift);
        for t in [0.5, 1.0] {
            let to = (grip.0 + travel.0 * t, grip.1 + travel.1 * t);
            self.pointer_to(to);
            let by = (
                f64::from(to.0) - f64::from(grip.0),
                f64::from(to.1) - f64::from(grip.1),
            );
            let by = (by.0 / self.scale, by.1 / self.scale);
            if b.enabled {
                let rect = vercel_resize_box(self.rects[at], self.which(at, handle), by, b, ratio);
                self.draft = Some(DraggedBoxDraft { at, rect });
            }
            let (x, y) = (travel.0 * t, travel.1 * t);
            self.expect(&format!("drag {name} by {x} and {y} points"), None)?;
        }
        Ok(grip)
    }

    fn drop_at(
        &mut self,
        step: &str,
        at: usize,
        handle: Option<usize>,
        grip: (f32, f32),
        travel: (f32, f32),
        shift: bool,
    ) -> Result<(), PatternError> {
        let to = (grip.0 + travel.0, grip.1 + travel.1);
        let by = (
            f64::from(to.0) - f64::from(grip.0),
            f64::from(to.1) - f64::from(grip.1),
        );
        let landed = self.dropped(at, handle, by, shift);
        let before = self.rects[at];
        let heard = self.changed(at, self.which(at, handle), landed);
        if !self.refusing {
            self.run.check(
                &format!("fixture: {step} changes the box"),
                true,
                before != landed,
            )?;
        }
        self.draft = None;
        self.release(to);
        if shift {
            self.run.rt.physical_input(PhysicalInput::Modifiers(PLAIN));
        }
        self.expect(step, heard)
    }

    fn drag_and_drop(
        &mut self,
        at: usize,
        handle: Option<usize>,
        shift: bool,
    ) -> Result<(), PatternError> {
        let handle = handle.or_else(|| self.handle_at(at, Handle::Move));
        let p = self.p;
        let b = &p.boxes[at];
        let name = match handle {
            Some(h) => format!("{} of {}", b.handles[h].name, b.name),
            None => b.name.clone(),
        };
        let travel = self.travel(at, handle, shift);
        let grip = self.drag_by(&name, at, handle, travel, shift)?;
        let with = if shift { " with Shift" } else { "" };
        self.drop_at(
            &format!("release {name}{with}"),
            at,
            handle,
            grip,
            travel,
            shift,
        )
    }

    fn drags(&mut self) -> Result<(), PatternError> {
        for handle in [
            Handle::SouthEast,
            Handle::NorthWest,
            Handle::East,
            Handle::North,
        ] {
            let h = self.handle_at(0, handle);
            self.drag_and_drop(0, h, false)?;
        }
        let at = self.ratio_box();
        for h in 0..self.p.boxes[at].handles.len() {
            self.drag_and_drop(at, Some(h), false)?;
        }
        Ok(())
    }

    fn under_threshold(&mut self) -> Result<(), PatternError> {
        for handle in [Handle::SouthEast, Handle::East] {
            let at = self.handle_at(0, handle);
            let name = self.p.boxes[0].handles[at.unwrap_or_default()].name.clone();
            let grip = self.uncovered_point(&format!("click {name}"), 0, at)?;
            self.press(&format!("press {name} without moving"), grip, 0, at)?;
            self.release(grip);
            self.expect(&format!("release {name} where it went down"), None)?;
            self.press(&format!("press {name} again"), grip, 0, at)?;
            let nudge = (grip.0 + 2.0, grip.1);
            self.pointer_to(nudge);
            self.expect(&format!("move {name} 2 points"), None)?;
            self.release(nudge);
            self.expect(
                &format!("release {name} 2 points from where it went down"),
                None,
            )?;
        }
        Ok(())
    }

    fn drag_cancelled(&mut self) -> Result<(), PatternError> {
        let corner = self.handle_at(0, Handle::SouthEast);
        for cancel in ["Escape", "a window blur"] {
            let travel = self.travel(0, corner, false);
            let grip = self.drag_by("the bottom right corner", 0, corner, travel, false)?;
            self.draft = None;
            let step = format!("{cancel} puts it back");
            match cancel {
                "Escape" => {
                    let escape = KeyEvent {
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
            self.expect(&step, None)?;
            self.release((grip.0 + travel.0, grip.1 + travel.1));
            self.expect(&format!("the release after {cancel}"), None)?;
        }
        Ok(())
    }

    fn shift_drag(&mut self) -> Result<(), PatternError> {
        for handle in [Handle::SouthEast, Handle::NorthWest] {
            let h = self.handle_at(0, handle);
            self.drag_and_drop(0, h, true)?;
        }
        let at = self.ratio_box();
        let resizes = (self.p.boxes[at].handles.iter()).position(|h| h.handle != Handle::Move);
        self.drag_and_drop(at, resizes, true)
    }

    fn move_drag(&mut self) -> Result<(), PatternError> {
        if !self.p.movable {
            return Ok(());
        }
        self.drag_and_drop(0, None, false)?;
        let at = self.ratio_box();
        self.drag_and_drop(at, None, false)
    }

    fn zoomed_drag(&mut self) -> Result<(), PatternError> {
        let zoom = self.p.zoom_key.clone();
        self.scale = self.p.zoom;
        self.ax_click("zoom the area", &zoom)?;
        let corner = self.handle_at(0, Handle::SouthEast);
        self.drag_and_drop(0, corner, false)?;
        if self.p.movable {
            self.drag_and_drop(0, None, false)?;
        }
        self.scale = 1.0;
        self.ax_click("zoom the area back", &zoom)
    }

    fn refused(&mut self) -> Result<(), PatternError> {
        let refuse = self.p.refuse_key.clone();
        self.refusing = true;
        self.ax_click("turn the app's refusal on", &refuse)?;
        let corner = self.handle_at(0, Handle::SouthEast).unwrap_or_default();
        self.focus_handle(0, corner)?;
        self.arrow_on(0, corner, Key::Left, PLAIN)?;
        self.drag_and_drop(0, Some(corner), false)?;
        self.refusing = false;
        self.ax_click("turn the app's refusal off", &refuse)
    }
}

fn words_for(mods: Mods) -> &'static str {
    match (mods.shift, mods.alt, mods.cmd, mods.ctrl) {
        (true, _, _, _) => " with Shift",
        (_, true, _, _) => " with Alt",
        (_, _, true, _) => " with ⌘",
        (_, _, _, true) => " with Control",
        _ => "",
    }
}

fn is_ratio_box(b: &ExpectedResizeBox) -> bool {
    let corner = b.handles.iter().any(|h| sides(h.handle).corner());
    let edge = b.handles.iter().any(|h| sides(h.handle).edge());
    b.enabled && b.aspect.is_some() && corner && edge
}

fn is_locked_box(b: &ExpectedResizeBox) -> bool {
    !b.enabled && !b.handles.is_empty()
}
