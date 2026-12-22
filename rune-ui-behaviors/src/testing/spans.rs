use std::collections::HashMap;

use rune::rune_a11y::Action as Ak;
use rune::rune_json::Value;
use rune::{Key, KeyEvent, Mods, Runtime};
use ui_behaviors::LayoutDirection;
use ui_behaviors::spans::{Axis, Edge};

use super::moving::js_round;
use super::overlay::{PLAIN, PatternRun, SHIFT};
use super::{FRAME, PatternError, PatternReport, actions, all, bounds, new_words, said, states};

const GROUP: &str = "group";

const ALT: Mods = Mods { alt: true, ..PLAIN };
const CMD: Mods = Mods { cmd: true, ..PLAIN };
const CTRL: Mods = Mods {
    ctrl: true,
    ..PLAIN
};

const READ_FRACTIONS: [f32; 2] = [0.4, 1.0];

const THRESHOLD_POINTS: f32 = 3.0;

const OFF_GRID_STEPS: f64 = 0.4;

/// Spans on tracks, between two focusable controls, by vercel's `createSpans` and its spans
/// examples. The check drives the arrows along and across the tracks on each axis and in each
/// direction, Shift with them, Delete and Backspace, keys with Alt, ⌘ or Control, a disabled
/// span, and pointer drags that draw, move and resize spans. After every step it reads what a
/// reader hears, said politely in vercel's English ("Added New, Cedar, 540 to 630."). It works
/// out every value a drag makes with JavaScript's arithmetic, as vercel's `onGrid` and `fit` do.
///
/// The app names each span by [`name`](Self::name) and shows the spans it holds as the name of
/// an element. It takes every change while its refusal is off
/// ([`refuse_key`](Self::refuse_key)), and the check counts the draws it takes to know the id of
/// the next one ([`drawn_id`](Self::drawn_id)).
#[derive(Clone, Debug)]
pub struct SpansPattern {
    /// A focusable control before the tracks, in tree order.
    pub before_key: String,
    /// The focusable control after the tracks, where Tab from the last span lands.
    pub after_key: String,
    /// The tracks in the order the arrows across them go through, which is also their tree
    /// order. There are three at least. The first holds only the first span, the second holds
    /// the second span, and the last holds no span at the start, so the check draws there. The
    /// check drags the first span to the line midway between the first two tracks, where the
    /// first track takes it, as vercel's `trackAt` takes the first of two tracks as near.
    pub tracks: Vec<ExpectedSpanTrack>,
    /// The spans the app holds at the start, in its order. Ids are unique, and every start and
    /// end is on the step grid. The first span is enabled, at least a step from either end of
    /// its track, and overlaps no span on the second track. The check drags each of its edges
    /// past the other, where vercel's `fit` stops it the least size from the other edge. The
    /// second span is enabled. A disabled span sits on a track that is neither the first nor the
    /// last.
    pub spans: Vec<ExpectedSpan>,
    /// What a span's element key starts with. Its id follows.
    pub span_keys: String,
    /// What the element key of a span's start edge starts with. The span's id follows. Each
    /// enabled span has its start edge inside it at its start.
    pub start_keys: String,
    /// What the element key of a span's end edge starts with. The span's id follows. Each enabled
    /// span has its end edge inside it at its end.
    pub end_keys: String,
    /// Where tracks start, a finite number.
    pub min: f64,
    /// Where tracks end, above [`min`](Self::min) and on the step grid from it.
    pub max: f64,
    /// What every start and end snaps to, and what an arrow moves by. A number above 0. A
    /// fractional step snaps with JavaScript's `toPrecision(15)` and `toFixed`, as vercel's
    /// `onGrid`. On screen a step is more than two and a half edges long. Then each edge lies
    /// inside its span, and the check can press a span a step long 0.4 of a step from its start,
    /// clear of its edges.
    pub step: f64,
    /// The shortest a drawn or resized span can be where the range and
    /// [`max_size`](Self::max_size) leave room, `None` for the step. A step at least.
    pub min_size: Option<f64>,
    /// The longest a span can be, if any.
    pub max_size: Option<f64>,
    /// The way tracks run: down for [`Axis::Y`], across for [`Axis::X`].
    pub axis: Axis,
    /// The direction the app lays the tracks out in.
    pub direction: LayoutDirection,
    /// Whether spans on one track can overlap. When they can't, a drag stops where it would.
    pub overlap: bool,
    /// How long a span a click on an empty stretch of track draws, if any. The check also
    /// presses an empty stretch, moves the pointer less than vercel's 3-point threshold and
    /// releases, which is a click too, so without `size` it draws nothing.
    pub size: Option<f64>,
    /// Whether overlapping spans share their track's breadth, in lanes by vercel's
    /// `stackSpans`. Without lanes each span takes the whole breadth.
    pub stacked: bool,
    /// How the app names a span from its title, its track's name, its start and its end, as in
    /// `"Standup, Atlas, 10:00 to 11:30"`. A reader hears this name in vercel's messages.
    pub name: fn(&str, &str, f64, f64) -> String,
    /// The id the app's `create` gives a drawn span: this text followed by one more than the
    /// number of draws the app took, as in `"new-1"`.
    pub drawn_id: String,
    /// The title the app gives a drawn span.
    pub drawn_title: String,
    /// Named by the spans the app holds, in its order, joined by `"; "`: each span's id, a
    /// space, its track's name, a space, its start, `" to "` and its end, each number as Rust
    /// prints an `f64`, as in `"standup Atlas 570 to 660"`.
    pub spans_key: String,
    /// A control, outside the Tab order between [`before_key`](Self::before_key) and
    /// [`after_key`](Self::after_key), whose assistive Click turns on the app's refusal of every
    /// change, and a second Click turns it off.
    pub refuse_key: String,
}

/// One track as the user should meet it: an unkeyed `group` named [`name`](Self::name), laid
/// out across the whole range from [`SpansPattern::min`] to [`SpansPattern::max`].
#[derive(Clone, Debug)]
pub struct ExpectedSpanTrack {
    /// The track's accessible name, unique among the tracks, and what spans' names call it.
    pub name: String,
}

/// One span the app holds at the start.
#[derive(Clone, Debug)]
pub struct ExpectedSpan {
    /// Its id, which its element key ends with.
    pub id: String,
    /// Its title, which [`SpansPattern::name`] puts in its name.
    pub title: String,
    /// Its track's index in [`SpansPattern::tracks`].
    pub track: usize,
    /// Where it starts.
    pub start: f64,
    /// Where it ends, after its start.
    pub end: f64,
    /// `false` for a span that reads as disabled and that no key or drag changes.
    pub enabled: bool,
}

pub(super) fn check<S: 'static>(
    rt: &mut Runtime<S>,
    p: &SpansPattern,
) -> Result<PatternReport, PatternError> {
    let mut c = SpansCheck::new(rt, p)?;
    c.expect("start", None)?;
    c.tab_order()?;
    c.keys()?;
    c.disabled()?;
    c.clicks()?;
    c.moves()?;
    c.resizes()?;
    c.limits()?;
    c.onto_another()?;
    c.draws()?;
    c.cancels()?;
    c.in_one_frame()?;
    c.refused()?;
    c.deletes()?;
    c.run.report.result()
}

#[derive(Clone, Debug, PartialEq)]
struct Held {
    id: String,
    title: String,
    track: usize,
    start: f64,
    end: f64,
    enabled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Act {
    Draw,
    Move,
    Resize,
    Delete,
}

#[derive(Clone, Copy)]
enum Keep {
    Start,
    End,
    Size,
}

enum Gesture {
    Move { grabbed: f64 },
    Resize(Edge),
    Draw { track: usize, at: f64 },
}

impl Gesture {
    fn act(&self) -> Act {
        match self {
            Gesture::Move { .. } => Act::Move,
            Gesture::Resize(_) => Act::Resize,
            Gesture::Draw { .. } => Act::Draw,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Lane {
    lane: usize,
    lanes: usize,
}

struct Grab {
    at: (f32, f32),
}

#[derive(Clone, Copy, PartialEq)]
enum Ring {
    Shown,
    Hidden,
}

struct Focus {
    key: String,
    ring: Ring,
}

struct Draft {
    spans: Vec<Held>,
    moved: bool,
}

struct Arrows {
    back: Key,
    forward: Key,
    before: Key,
    after: Key,
}

type Rect4 = [f32; 4];

struct SpansCheck<'a, 'p, S: 'static> {
    run: PatternRun<'a, S>,
    p: &'p SpansPattern,
    held: Vec<Held>,
    draft: Option<Draft>,
    boxes: Vec<Rect4>,
    focus: Option<Focus>,
    heard: String,
    refusing: bool,
    draws: usize,
}

fn half(v: f32) -> f32 {
    (v * 2.0).round() / 2.0
}

fn lerp(from: (f32, f32), to: (f32, f32), t: f32) -> (f32, f32) {
    (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t)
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

fn free(spans: &[Held], span: &Held) -> bool {
    spans.iter().all(|other| {
        other.id == span.id
            || other.track != span.track
            || other.end <= span.start
            || other.start >= span.end
    })
}

fn replaced(spans: &[Held], span: &Held) -> Vec<Held> {
    match spans.iter().any(|other| other.id == span.id) {
        true => (spans.iter())
            .map(|other| match other.id == span.id {
                true => span.clone(),
                false => other.clone(),
            })
            .collect(),
        false => spans.iter().cloned().chain([span.clone()]).collect(),
    }
}

fn lanes(spans: &[Held]) -> Vec<Lane> {
    let mut out = vec![Lane::default(); spans.len()];
    let mut tracks: Vec<usize> = Vec::new();
    for s in spans {
        if !tracks.contains(&s.track) {
            tracks.push(s.track);
        }
    }
    for track in tracks {
        let mut on: Vec<usize> = (0..spans.len())
            .filter(|&i| spans[i].track == track)
            .collect();
        on.sort_by(|&a, &b| {
            let (a, b) = (&spans[a], &spans[b]);
            (a.start.total_cmp(&b.start)).then(b.end.total_cmp(&a.end))
        });
        let mut group: Vec<usize> = Vec::new();
        let mut ends: Vec<f64> = Vec::new();
        let mut group_end = f64::NEG_INFINITY;
        for i in on {
            let s = &spans[i];
            if s.start >= group_end {
                for &g in &group {
                    out[g].lanes = ends.len();
                }
                group.clear();
                ends.clear();
            }
            let lane = match ends.iter().position(|&end| end <= s.start) {
                Some(lane) => {
                    ends[lane] = s.end;
                    lane
                }
                None => {
                    ends.push(s.end);
                    ends.len() - 1
                }
            };
            out[i].lane = lane;
            group.push(i);
            group_end = match group_end == f64::NEG_INFINITY {
                true => s.end,
                false => group_end.max(s.end),
            };
        }
        for &g in &group {
            out[g].lanes = ends.len();
        }
    }
    out
}

fn on_grid(v: f64, min: f64, step: f64, round: fn(f64) -> f64) -> f64 {
    let count = js_to_precision_15((v - min) / step);
    let decimals = js_decimals(step).max(js_decimals(min));
    js_to_fixed(min + round(count) * step, decimals)
}

/// How many decimals JavaScript's `String(v)` gives `v` once its exponent is spread out, as
/// vercel's `decimalsOf`. Rust prints the same shortest digits without an exponent.
fn js_decimals(v: f64) -> usize {
    if !v.is_finite() || v.fract() == 0.0 {
        return 0;
    }
    let text = v.to_string();
    text.split_once('.')
        .map_or(0, |(_, fraction)| fraction.len())
}

/// JavaScript's `Number(v.toPrecision(15))`, which keeps 15 significant digits of `v`'s exact
/// value and rounds a tie away from zero.
fn js_to_precision_15(v: f64) -> f64 {
    if !v.is_finite() || v == 0.0 {
        return v;
    }
    let (whole, fraction) = exact_digits(v);
    let first = match whole.trim_start_matches('0') {
        "" => -(fraction.bytes().take_while(|&b| b == b'0').count() as i64) - 1,
        digits => digits.len() as i64 - 1,
    };
    rounded_at(v, 14 - first)
}

/// JavaScript's `Number(v.toFixed(places))`, which rounds `v`'s exact value at `places` decimals
/// and a tie away from zero, and leaves `v` from 1e21 up.
fn js_to_fixed(v: f64, places: usize) -> f64 {
    if !v.is_finite() || v.abs() >= 1e21 {
        return v;
    }
    rounded_at(v, places as i64) + 0.0
}

fn exact_digits(v: f64) -> (String, String) {
    let text = format!("{:.1100}", v.abs());
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    (whole.to_owned(), fraction.to_owned())
}

fn rounded_at(v: f64, places: i64) -> f64 {
    let (whole, fraction) = exact_digits(v);
    let digits = format!("{whole}{fraction}");
    let cut = (whole.len() as i64 + places).clamp(0, digits.len() as i64) as usize;
    let (kept, dropped) = digits.split_at(cut);
    let mut kept: Vec<u8> = format!("0{kept}").into_bytes();
    if dropped.as_bytes().first().is_some_and(|&d| d >= b'5') {
        for d in kept.iter_mut().rev() {
            match *d {
                b'9' => *d = b'0',
                _ => {
                    *d += 1;
                    break;
                }
            }
        }
    }
    let kept = String::from_utf8(kept).unwrap_or_default();
    let magnitude: f64 = format!("{kept}e{}", -places).parse().unwrap_or(v.abs());
    match v < 0.0 {
        true => -magnitude,
        false => magnitude,
    }
}

impl<'a, 'p, S: 'static> SpansCheck<'a, 'p, S> {
    fn new(rt: &'a mut Runtime<S>, p: &'p SpansPattern) -> Result<Self, PatternError> {
        let mut run = PatternRun::new(rt);
        let mut names: Vec<_> = p.tracks.iter().map(|t| &t.name).collect();
        names.sort();
        names.dedup();
        run.check(
            "fixture: three tracks at least, with unique names",
            (true, p.tracks.len()),
            (p.tracks.len() >= 3, names.len()),
        )?;
        let mut ids: Vec<_> = p.spans.iter().map(|s| &s.id).collect();
        ids.sort();
        ids.dedup();
        run.check("fixture: unique span ids", p.spans.len(), ids.len())?;
        let on_grid = |v: f64| on_grid(v, p.min, p.step, js_round) == v;
        run.check(
            "fixture: a finite min, a step above 0, and a max above min on the grid",
            true,
            p.min.is_finite() && p.step > 0.0 && p.max > p.min && on_grid(p.max),
        )?;
        let last = p.tracks.len().saturating_sub(1);
        let placed = p.spans.iter().all(|s| {
            s.track < p.tracks.len()
                && on_grid(s.start)
                && on_grid(s.end)
                && p.min <= s.start
                && s.start < s.end
                && s.end <= p.max
        });
        run.check(
            "fixture: every span on a track, on the grid, inside the range",
            true,
            placed,
        )?;
        let first = p.spans.first();
        let second = p.spans.get(1);
        let a_alone = first.is_some_and(|a| {
            a.enabled
                && a.track == 0
                && a.start - p.step >= p.min
                && a.end + p.step <= p.max
                && p.spans.iter().filter(|s| s.track == 0).count() == 1
        });
        let a_fits = first.is_some_and(|a| {
            (p.spans.iter().filter(|s| s.track == 1)).all(|s| s.end <= a.start || s.start >= a.end)
        });
        let b = second.is_some_and(|b| b.enabled && b.track == 1);
        let locked = (p.spans.iter()).any(|s| !s.enabled && s.track != 0 && s.track != last);
        let empty = p.spans.iter().all(|s| s.track != last);
        run.check(
            "fixture: the first span enabled, alone on the first track a step from its ends, and \
             clear of the second track's spans; the second enabled on the second track; a \
             disabled span on a middle track; the last track empty",
            true,
            a_alone && a_fits && b && locked && empty,
        )?;
        let least = p.min_size.unwrap_or(p.step);
        run.check(
            "fixture: a least size of a step at least",
            true,
            least >= p.step,
        )?;
        let tree = run.settle("start")?;
        let mut boxes = Vec::new();
        for track in &p.tracks {
            let name = track.name.as_str();
            let found = all(&tree, |n| {
                n["role"] == GROUP && n["name"] == name && n.get("key").is_none()
            });
            run.check(
                &format!("start: one unkeyed group named {name}"),
                1,
                found.len(),
            )?;
            let rects: Vec<Rect4> = (run.rt.elements().into_iter())
                .filter(|e| e.role == GROUP && e.label.as_deref() == Some(name))
                .filter(|e| e.key.is_none() && !e.exiting)
                .map(|e| e.rect)
                .collect();
            run.check(
                &format!("start: the unkeyed group named {name} has one laid out rect"),
                1,
                rects.len(),
            )?;
            boxes.push(rects[0]);
        }
        let heard = said(&tree);
        let held = (p.spans.iter())
            .map(|s| Held {
                id: s.id.clone(),
                title: s.title.clone(),
                track: s.track,
                start: s.start,
                end: s.end,
                enabled: s.enabled,
            })
            .collect();
        Ok(SpansCheck {
            run,
            p,
            held,
            draft: None,
            boxes,
            focus: None,
            heard,
            refusing: false,
            draws: 0,
        })
    }

    fn rtl(&self) -> bool {
        self.p.direction == LayoutDirection::RightToLeft
    }

    fn range(&self) -> f64 {
        match self.p.max - self.p.min {
            r if r == 0.0 || r.is_nan() => 1.0,
            r => r,
        }
    }

    fn least(&self) -> f64 {
        self.p.min_size.unwrap_or(self.p.step).max(self.p.step)
    }

    fn longest(&self) -> f64 {
        self.p.max_size.unwrap_or(self.p.max - self.p.min)
    }

    fn snap(&self, v: f64, round: fn(f64) -> f64) -> f64 {
        on_grid(v, self.p.min, self.p.step, round)
    }

    fn fit(&self, mut span: Held, keep: Keep) -> Held {
        let (lo, hi, longest, least) = (self.p.min, self.p.max, self.longest(), self.least());
        match keep {
            Keep::Size => {
                let size = span.end - span.start;
                span.start = span.start.max(lo).min(hi - size);
                span.end = span.start + size;
            }
            Keep::Start => {
                span.end = hi
                    .min(span.start + longest)
                    .min(span.end.max(span.start + least));
            }
            Keep::End => {
                span.start = lo
                    .max(span.end - longest)
                    .max(span.start.min(span.end - least));
            }
        }
        span
    }

    fn allowed(&self, spans: &[Held], span: &Held) -> bool {
        self.p.overlap || free(spans, span)
    }

    fn label(&self, s: &Held) -> String {
        let track = &self.p.tracks[s.track].name;
        (self.p.name)(&s.title, track, s.start, s.end)
    }

    fn message(&self, act: Act, s: &Held) -> String {
        let label = self.label(s);
        match act {
            Act::Draw => format!("Added {label}."),
            Act::Delete => format!("Deleted {label}."),
            Act::Move | Act::Resize => format!("{label}."),
        }
    }

    fn key_of(&self, id: &str) -> String {
        format!("{}{id}", self.p.span_keys)
    }

    fn shown(&self) -> &[Held] {
        match &self.draft {
            Some(draft) => &draft.spans,
            None => &self.held,
        }
    }

    fn find(&self, id: &str) -> Held {
        let found = self.held.iter().find(|s| s.id == id);
        found.cloned().unwrap_or_else(|| self.held[0].clone())
    }

    fn arrows(&self) -> Arrows {
        let rtl = self.rtl();
        let (back, forward, before, after) = match (self.p.axis, rtl) {
            (Axis::Y, false) => (Key::Up, Key::Down, Key::Left, Key::Right),
            (Axis::Y, true) => (Key::Up, Key::Down, Key::Right, Key::Left),
            (Axis::X, false) => (Key::Left, Key::Right, Key::Up, Key::Down),
            (Axis::X, true) => (Key::Right, Key::Left, Key::Up, Key::Down),
        };
        Arrows {
            back,
            forward,
            before,
            after,
        }
    }

    fn value_at(&self, t: usize, (x, y): (f32, f32)) -> f64 {
        let [tx, ty, tw, th] = self.boxes[t].map(f64::from);
        let (x, y) = (f64::from(x), f64::from(y));
        let mut fraction = match self.p.axis {
            Axis::Y if th != 0.0 => (y - ty) / th,
            Axis::X if tw != 0.0 => (x - tx) / tw,
            _ => 0.0,
        };
        if self.p.axis == Axis::X && self.rtl() {
            fraction = 1.0 - fraction;
        }
        self.p.min + fraction.clamp(0.0, 1.0) * (self.p.max - self.p.min)
    }

    fn track_at(&self, (x, y): (f32, f32)) -> usize {
        let mut best: Option<(usize, f32)> = None;
        for (t, &[bx, by, bw, bh]) in self.boxes.iter().enumerate() {
            let (at, from, to) = match self.p.axis {
                Axis::Y => (x, bx, bx + bw),
                Axis::X => (y, by, by + bh),
            };
            let distance = match at {
                at if at < from => from - at,
                at if at > to => at - to,
                _ => 0.0,
            };
            if best.is_none_or(|(_, nearest)| distance < nearest) {
                best = Some((t, distance));
            }
        }
        best.map_or(0, |(t, _)| t)
    }

    fn along(&self, t: usize, v: f64) -> f32 {
        let [tx, ty, tw, th] = self.boxes[t].map(f64::from);
        let fraction = (v - self.p.min) / self.range();
        let at = match (self.p.axis, self.rtl()) {
            (Axis::Y, _) => ty + fraction * th,
            (Axis::X, false) => tx + fraction * tw,
            (Axis::X, true) => tx + tw - fraction * tw,
        };
        at as f32
    }

    fn point(&self, along: f32, across: f32) -> (f32, f32) {
        match self.p.axis {
            Axis::Y => (across, along),
            Axis::X => (along, across),
        }
    }

    fn across_middle(&self, [x, y, w, h]: Rect4) -> f32 {
        match self.p.axis {
            Axis::Y => x + w / 2.0,
            Axis::X => y + h / 2.0,
        }
    }

    fn place(&self, s: &Held, Lane { lane, lanes }: Lane) -> Rect4 {
        let [tx, ty, tw, th] = self.boxes[s.track].map(f64::from);
        let range = self.range();
        let (from, size) = ((s.start - self.p.min) / range, (s.end - s.start) / range);
        let (first, share) = match self.p.stacked && lanes > 0 {
            true => (lane as f64 / lanes as f64, 1.0 / lanes as f64),
            false => (0.0, 1.0),
        };
        let rect = match (self.p.axis, self.rtl()) {
            (Axis::Y, rtl) => {
                let x = match rtl {
                    true => tx + tw - (first + share) * tw,
                    false => tx + first * tw,
                };
                [x, ty + from * th, share * tw, size * th]
            }
            (Axis::X, rtl) => {
                let x = match rtl {
                    true => tx + tw - (from + size) * tw,
                    false => tx + from * tw,
                };
                [x, ty + first * th, size * tw, share * th]
            }
        };
        rect.map(|v| v as f32)
    }

    fn placed(&self, id: &str) -> Rect4 {
        let shown = self.shown();
        let lanes = lanes(shown);
        let at = shown.iter().position(|s| s.id == id).unwrap_or_default();
        self.place(&shown[at], lanes[at])
    }

    fn grab(&self, s: &Held) -> Grab {
        let steps = ((s.end - s.start) / self.p.step).round();
        let v = s.start + self.p.step * ((steps / 2.0).floor() + OFF_GRID_STEPS);
        let across = self.across_middle(self.placed(&s.id));
        Grab {
            at: self.point(self.along(s.track, v), across),
        }
    }

    fn between_lines(&self, of: f64) -> f64 {
        let v = self.p.min + of * (self.p.max - self.p.min);
        self.snap(v, f64::floor) + OFF_GRID_STEPS * self.p.step
    }

    fn points_for(&self, t: usize, dv: f64) -> f32 {
        self.along(t, self.p.min + dv) - self.along(t, self.p.min)
    }

    fn shifted(&self, at: (f32, f32), along: f32) -> (f32, f32) {
        match self.p.axis {
            Axis::Y => (at.0, at.1 + along),
            Axis::X => (at.0 + along, at.1),
        }
    }

    fn focus_on(&mut self, key: Option<&str>, ring: Ring) {
        self.focus = key.map(|key| Focus {
            key: key.to_owned(),
            ring,
        });
    }

    fn hide_ring(&mut self) {
        if let Some(focus) = &mut self.focus {
            focus.ring = Ring::Hidden;
        }
    }

    fn fixture(&mut self, what: &str, holds: bool) -> Result<(), PatternError> {
        self.run.check(&format!("fixture: {what}"), true, holds)
    }

    fn expect(&mut self, step: &str, heard: Option<String>) -> Result<(), PatternError> {
        let tree = self.run.settle(step)?;
        self.tracks(step, &tree)?;
        self.spans(step, &tree)?;
        self.edges(step)?;
        self.held_now(step, &tree)?;
        let now = said(&tree);
        let words = new_words(now.clone(), &self.heard);
        let read = words.map(|words| (words, said_politely(&tree)));
        self.run.check(
            &format!("{step}: what a reader hears, and whether politely"),
            heard.map(|words| (words, true)),
            read,
        )?;
        self.heard = now;
        match &self.focus {
            Some(focus) => (self.run).focused(step, &focus.key, focus.ring == Ring::Shown),
            None => self.run.nothing_focused(step),
        }
    }

    fn tracks(&mut self, step: &str, tree: &Value) -> Result<(), PatternError> {
        let prefix = self.p.span_keys.as_str();
        let is_span = |n: &Value| n["key"].as_str().is_some_and(|k| k.starts_with(prefix));
        for (t, track) in self.p.tracks.iter().enumerate() {
            let name = track.name.as_str();
            let found = all(tree, |n| {
                n["role"] == GROUP && n["name"] == name && n.get("key").is_none()
            });
            self.run.check(
                &format!("{step}: one unkeyed group named {name}"),
                1,
                found.len(),
            )?;
            self.run.check(
                &format!("{step}: {name} laid out where it was at the start"),
                self.boxes[t].map(half),
                bounds(found[0]).map(half),
            )?;
            let read: Vec<&str> = (all(found[0], is_span).into_iter())
                .filter_map(|n| n["key"].as_str())
                .collect();
            let expected: Vec<String> = (self.shown().iter())
                .filter(|s| s.track == t)
                .map(|s| self.key_of(&s.id))
                .collect();
            self.run.check(
                &format!("{step}: the spans in {name}, in order"),
                expected,
                read.into_iter().map(str::to_owned).collect::<Vec<_>>(),
            )?;
        }
        let count = all(tree, is_span).len();
        self.run.check(
            &format!("{step}: how many spans the tree holds"),
            self.shown().len(),
            count,
        )
    }

    fn spans(&mut self, step: &str, tree: &Value) -> Result<(), PatternError> {
        let shown = self.shown().to_vec();
        let lanes = lanes(&shown);
        for (s, lane) in shown.iter().zip(lanes) {
            let key = self.key_of(&s.id);
            let node = self.run.keyed(step, tree, &key)?;
            let acts = actions(node);
            let text = |field: &str| node[field].as_str().unwrap_or_default().to_owned();
            let read = (
                text("role"),
                text("name"),
                states(node).contains(&"disabled"),
                acts.contains(&"focus"),
                acts.contains(&"click"),
            );
            let drawn = bounds(node).map(half);
            let expected = (GROUP.to_owned(), self.label(s), !s.enabled, true, false);
            self.run.check(
                &format!(
                    "{step}: {}'s role, name, disabled state, Tab stop and no click",
                    s.id
                ),
                expected,
                read,
            )?;
            self.run.check(
                &format!("{step}: {} drawn at its range, in lane {lane:?}", s.id),
                self.place(s, lane).map(half),
                drawn,
            )?;
        }
        Ok(())
    }

    fn edges(&mut self, step: &str) -> Result<(), PatternError> {
        let rects: HashMap<String, Vec<Rect4>> =
            (self.run.rt.elements().into_iter()).fold(HashMap::new(), |mut found, e| {
                if let (Some(key), false) = (e.key, e.exiting) {
                    found.entry(key).or_default().push(e.rect);
                }
                found
            });
        let shown = self.shown().to_vec();
        let lanes = lanes(&shown);
        for (s, lane) in shown.iter().zip(lanes) {
            if !s.enabled {
                continue;
            }
            let [sx, sy, sw, sh] = self.place(s, lane).map(half);
            for (edge, value) in [(Edge::Start, s.start), (Edge::End, s.end)] {
                let key = self.edge_key(&s.id, edge);
                let found = rects.get(&key).cloned().unwrap_or_default();
                self.run
                    .check(&format!("{step}: one element keyed {key}"), 1, found.len())?;
                let [x, y, w, h] = found[0].map(half);
                let inside = sx <= x && x + w <= sx + sw && sy <= y && y + h <= sy + sh;
                let line = half(self.along(s.track, value));
                let (from, to) = match self.p.axis {
                    Axis::X => (x, x + w),
                    Axis::Y => (y, y + h),
                };
                self.run.check(
                    &format!(
                        "{step}: {}'s {edge:?} edge lies inside it at its {edge:?}",
                        s.id
                    ),
                    (true, true),
                    (inside, from == line || to == line),
                )?;
            }
        }
        Ok(())
    }

    fn edge_key(&self, id: &str, edge: Edge) -> String {
        match edge {
            Edge::Start => format!("{}{id}", self.p.start_keys),
            Edge::End => format!("{}{id}", self.p.end_keys),
        }
    }

    fn edge_rect(&self, id: &str, edge: Edge) -> Option<Rect4> {
        let key = self.edge_key(id, edge);
        (self.run.rt.elements().into_iter())
            .find(|e| !e.exiting && e.key.as_deref() == Some(key.as_str()))
            .map(|e| e.rect)
    }

    fn held_now(&mut self, step: &str, tree: &Value) -> Result<(), PatternError> {
        let node = self.run.keyed(step, tree, &self.p.spans_key)?;
        let read = node["name"].as_str().unwrap_or_default().to_owned();
        let expected: Vec<String> = (self.held.iter())
            .map(|s| {
                let track = &self.p.tracks[s.track].name;
                format!("{} {track} {} to {}", s.id, s.start, s.end)
            })
            .collect();
        self.run.check(
            &format!("{step}: the spans the app holds"),
            expected.join("; "),
            read,
        )
    }

    fn order(&self) -> Vec<String> {
        let spans = (0..self.p.tracks.len()).flat_map(|t| {
            (self.held.iter())
                .filter(move |s| s.track == t)
                .map(|s| self.key_of(&s.id))
        });
        [self.p.before_key.clone()]
            .into_iter()
            .chain(spans)
            .chain([self.p.after_key.clone()])
            .collect()
    }

    fn tab_order(&mut self) -> Result<(), PatternError> {
        let order = self.order();
        self.focus_before()?;
        for key in &order[1..] {
            self.focus_on(Some(key), Ring::Shown);
            self.run.key(&format!("Tab onto {key}"), Key::Tab, PLAIN)?;
            self.expect(&format!("Tab onto {key}"), None)?;
        }
        for key in order[..order.len() - 1].iter().rev() {
            self.focus_on(Some(key), Ring::Shown);
            let step = format!("Shift-Tab back onto {key}");
            self.run.key(&step, Key::Tab, SHIFT)?;
            self.expect(&step, None)?;
        }
        Ok(())
    }

    fn focus_before(&mut self) -> Result<(), PatternError> {
        let before = self.p.before_key.clone();
        let step = "focus the control before the tracks";
        self.run.focus(step, &before)?;
        self.focus_on(Some(&before), Ring::Shown);
        self.expect(step, None)
    }

    fn focus_span(&mut self, id: &str) -> Result<(), PatternError> {
        let key = self.key_of(id);
        let step = format!("focus {id}");
        self.run.focus(&step, &key)?;
        self.focus_on(Some(&key), Ring::Shown);
        self.expect(&step, None)
    }

    fn model_key(&mut self, id: &str, key: &Key, mods: Mods) -> Option<String> {
        let span = self.held.iter().find(|s| s.id == id)?.clone();
        if self.draft.is_some() || mods.alt || mods.ctrl || mods.cmd || !span.enabled {
            return None;
        }
        let arrows = self.arrows();
        let (next, act) = if matches!(key, Key::Delete | Key::Backspace) {
            if self.refusing {
                return None;
            }
            let order = self.order();
            let at = order.iter().position(|k| *k == self.key_of(id));
            let next_stop = at.and_then(|at| order.get(at + 1)).cloned();
            self.held.retain(|s| s.id != id);
            self.focus_on(next_stop.as_deref(), Ring::Shown);
            return Some(self.message(Act::Delete, &span));
        } else if *key == arrows.back || *key == arrows.forward {
            let by = match *key == arrows.forward {
                true => self.p.step,
                false => -self.p.step,
            };
            match mods.shift {
                true => {
                    let end = span.end + by;
                    let next = self.fit(
                        Held {
                            end,
                            ..span.clone()
                        },
                        Keep::Start,
                    );
                    (next, Act::Resize)
                }
                false => {
                    let (start, end) = (span.start + by, span.end + by);
                    let next = Held {
                        start,
                        end,
                        ..span.clone()
                    };
                    (self.fit(next, Keep::Size), Act::Move)
                }
            }
        } else if (*key == arrows.before || *key == arrows.after) && !mods.shift {
            let track = match *key == arrows.after {
                true => span.track.checked_add(1),
                false => span.track.checked_sub(1),
            };
            let track = track.filter(|&t| t < self.p.tracks.len())?;
            (
                Held {
                    track,
                    ..span.clone()
                },
                Act::Move,
            )
        } else {
            return None;
        };
        if next == span {
            return None;
        }
        let result = replaced(&self.held, &next);
        if !self.allowed(&result, &next) || self.refusing {
            return None;
        }
        self.held = result;
        Some(self.message(act, &next))
    }

    fn key_on(&mut self, id: &str, key: Key, mods: Mods) -> Result<(), PatternError> {
        let step = format!("{key:?}{} on {id}", words_for(mods));
        if let Some(focus) = &mut self.focus {
            focus.ring = Ring::Shown;
        }
        let heard = self.model_key(id, &key, mods);
        self.run.key(&step, key, mods)?;
        self.expect(&step, heard)
    }

    fn keys(&mut self) -> Result<(), PatternError> {
        let a = self.p.spans[0].id.clone();
        let arrows = self.arrows();
        self.focus_span(&a)?;
        let before = self.find(&a);
        self.key_on(&a, arrows.forward.clone(), PLAIN)?;
        let moved = self.find(&a);
        self.fixture("the forward arrow moves the first span", moved != before)?;
        self.key_on(&a, arrows.back.clone(), PLAIN)?;
        self.key_on(&a, arrows.forward.clone(), SHIFT)?;
        self.key_on(&a, arrows.back.clone(), SHIFT)?;
        self.key_on(&a, arrows.back.clone(), SHIFT)?;
        self.key_on(&a, arrows.forward.clone(), SHIFT)?;
        self.key_on(&a, arrows.after.clone(), PLAIN)?;
        let across = self.find(&a);
        self.fixture(
            "the arrow after moves the first span to the second track",
            across.track == 1,
        )?;
        self.key_on(&a, arrows.before.clone(), PLAIN)?;
        self.key_on(&a, arrows.before.clone(), PLAIN)?;
        self.key_on(&a, arrows.after.clone(), SHIFT)?;
        for mods in [ALT, CMD, CTRL] {
            self.key_on(&a, arrows.forward.clone(), mods)?;
            self.key_on(&a, arrows.after.clone(), mods)?;
            self.key_on(&a, Key::Delete, mods)?;
        }
        Ok(())
    }

    fn locked(&self) -> Held {
        let found = self.held.iter().find(|s| !s.enabled);
        found.cloned().unwrap_or_else(|| self.held[0].clone())
    }

    fn disabled(&mut self) -> Result<(), PatternError> {
        let d = self.locked();
        let arrows = self.arrows();
        self.focus_span(&d.id)?;
        for (key, mods) in [
            (arrows.forward.clone(), PLAIN),
            (arrows.back.clone(), SHIFT),
            (arrows.after.clone(), PLAIN),
            (Key::Delete, PLAIN),
            (Key::Backspace, PLAIN),
        ] {
            self.key_on(&d.id, key, mods)?;
        }
        self.focus_before()?;
        let (x, y) = self.grab(&d).at;
        let step = format!("press {}", d.id);
        self.run.rt.pointer_move(x, y);
        self.run.rt.pointer_down(x, y);
        self.run.rt.frame(FRAME);
        self.focus_on(Some(&self.key_of(&d.id)), Ring::Hidden);
        self.expect(&step, None)?;
        let to = self.shifted((x, y), self.points_for(d.track, 2.4 * self.p.step));
        self.pointer_to(to);
        self.expect(&format!("a drag of {} changes nothing", d.id), None)?;
        self.release(to);
        self.expect("its release changes nothing", None)
    }

    fn pointer_to(&mut self, at: (f32, f32)) {
        self.run.rt.pointer_move(at.0, at.1);
        self.run.rt.frame(FRAME);
    }

    fn release(&mut self, at: (f32, f32)) {
        self.run.rt.pointer_up(at.0, at.1);
        self.run.rt.frame(FRAME);
    }

    fn press(
        &mut self,
        step: &str,
        at: (f32, f32),
        g: &Gesture,
        id: &str,
    ) -> Result<(), PatternError> {
        self.run.rt.pointer_move(at.0, at.1);
        self.run.rt.pointer_down(at.0, at.1);
        self.run.rt.frame(FRAME);
        match g {
            Gesture::Draw { .. } => self.hide_ring(),
            _ => self.focus_on(Some(&self.key_of(id)), Ring::Hidden),
        }
        self.expect(step, None)
    }

    fn grips_clear(&mut self, step: &str, s: &Held, at: (f32, f32)) -> Result<(), PatternError> {
        let grips: Vec<Rect4> = [Edge::Start, Edge::End]
            .into_iter()
            .filter_map(|edge| self.edge_rect(&s.id, edge))
            .collect();
        let clear = (grips.iter())
            .all(|&[gx, gy, gw, gh]| at.0 < gx || at.0 > gx + gw || at.1 < gy || at.1 > gy + gh);
        self.fixture(
            &format!("{step}: a point on {} that no edge covers", s.id),
            clear,
        )
    }

    fn next(&self, g: &Gesture, base: &Held, at: (f32, f32)) -> Held {
        match g {
            Gesture::Move { grabbed } => {
                let track = self.track_at(at);
                let start = self.snap(self.value_at(track, at) - grabbed, js_round);
                let end = start + base.end - base.start;
                let next = Held {
                    track,
                    start,
                    end,
                    ..base.clone()
                };
                self.fit(next, Keep::Size)
            }
            Gesture::Resize(edge) => {
                let v = self.snap(self.value_at(base.track, at), js_round);
                match edge {
                    Edge::Start => self.fit(
                        Held {
                            start: v,
                            ..base.clone()
                        },
                        Keep::End,
                    ),
                    Edge::End => self.fit(
                        Held {
                            end: v,
                            ..base.clone()
                        },
                        Keep::Start,
                    ),
                }
            }
            Gesture::Draw { track, at: from } => {
                let v = self.value_at(*track, at);
                match v >= *from {
                    true => {
                        let end = self.snap(v, f64::ceil);
                        self.fit(
                            Held {
                                start: *from,
                                end,
                                ..base.clone()
                            },
                            Keep::Start,
                        )
                    }
                    false => {
                        let start = self.snap(v, f64::floor);
                        let end = from + self.p.step;
                        self.fit(
                            Held {
                                start,
                                end,
                                ..base.clone()
                            },
                            Keep::End,
                        )
                    }
                }
            }
        }
    }

    fn sample(&mut self, g: &Gesture, base: &Held, at: (f32, f32)) {
        let span = self.next(g, base, at);
        let Some(draft) = &self.draft else {
            return;
        };
        let spans = replaced(&draft.spans, &span);
        if self.allowed(&spans, &span) {
            self.draft = Some(Draft { spans, moved: true });
        }
    }

    fn model_release(&mut self, g: &Gesture, id: &str) -> Option<String> {
        let draft = self.draft.take()?;
        if !draft.moved || self.refusing {
            return None;
        }
        let act = g.act();
        let span = draft.spans.iter().find(|s| s.id == id).cloned();
        self.held = draft.spans;
        if act == Act::Draw {
            self.draws += 1;
        }
        span.map(|s| self.message(act, &s))
    }

    fn drag(
        &mut self,
        name: &str,
        g: Gesture,
        base: &Held,
        from: (f32, f32),
        to: (f32, f32),
    ) -> Result<(), PatternError> {
        let first = lerp(from, to, READ_FRACTIONS[0]);
        let travel = (first.0 - from.0).hypot(first.1 - from.1);
        self.fixture(
            &format!("{name}: the first read is past vercel's 3-point threshold"),
            travel >= THRESHOLD_POINTS,
        )?;
        self.press(&format!("press {name}"), from, &g, &base.id)?;
        self.draft = Some(Draft {
            spans: self.held.clone(),
            moved: false,
        });
        for t in READ_FRACTIONS {
            self.pointer_to(lerp(from, to, t));
            self.sample(&g, base, lerp(from, to, t));
            self.expect(&format!("drag {name} {t} of the way"), None)?;
        }
        let heard = self.model_release(&g, &base.id);
        self.release(to);
        self.expect(&format!("release {name}"), heard)
    }

    fn move_by(&mut self, id: &str, along: f64, across: Option<usize>) -> Result<(), PatternError> {
        let s = self.find(id);
        let (x, y) = self.grab(&s).at;
        let name = format!("{id} by {along} steps");
        self.grips_clear(&format!("press {name}"), &s, (x, y))?;
        let to = self.shifted((x, y), self.points_for(s.track, along * self.p.step));
        let to = match across {
            Some(t) => {
                let across = self.across_middle(self.boxes[t]);
                match self.p.axis {
                    Axis::Y => (across, to.1),
                    Axis::X => (to.0, across),
                }
            }
            None => to,
        };
        let grabbed = self.value_at(s.track, (x, y)) - s.start;
        self.drag(&name, Gesture::Move { grabbed }, &s, (x, y), to)
    }

    fn edge_line(&self, s: &Held, edge: Edge) -> (f32, f32) {
        let value = match edge {
            Edge::Start => s.start,
            Edge::End => s.end,
        };
        let across = self.across_middle(self.placed(&s.id));
        self.point(self.along(s.track, value), across)
    }

    fn resize_to(
        &mut self,
        id: &str,
        edge: Edge,
        to: Option<f64>,
        by: f64,
    ) -> Result<(), PatternError> {
        let s = self.find(id);
        let line = self.edge_line(&s, edge);
        let grip = self.edge_rect(id, edge);
        let from = grip.map_or(line, |[x, y, w, h]| (x + w / 2.0, y + h / 2.0));
        let to = match to {
            Some(value) => {
                let along = self.along(s.track, value);
                let past = self.points_for(s.track, (value - s.start).signum() * self.p.step / 2.0);
                self.shifted(self.point(along, self.across_middle(self.placed(id))), past)
            }
            None => self.shifted(from, self.points_for(s.track, by * self.p.step)),
        };
        let name = format!("{id}'s {edge:?} edge");
        self.drag(&name, Gesture::Resize(edge), &s, from, to)
    }

    fn resize_past_the_other_edge(&mut self, id: &str, edge: Edge) -> Result<(), PatternError> {
        let s = self.find(id);
        let past = match edge {
            Edge::Start => s.end + self.p.step,
            Edge::End => s.start - self.p.step,
        };
        self.fixture(
            &format!("{id} has a step of room past its {edge:?} edge's other edge"),
            self.p.min <= past && past <= self.p.max,
        )?;
        self.resize_to(id, edge, Some(past), 0.0)?;
        let after = self.find(id);
        let (stopped, at) = match edge {
            Edge::Start => (s.end - self.least(), after.start),
            Edge::End => (s.start + self.least(), after.end),
        };
        self.run.check(
            &format!("{id}'s {edge:?} edge dragged past the other stops the least size from it"),
            stopped,
            at,
        )
    }

    fn clicks(&mut self) -> Result<(), PatternError> {
        let a = self.find(&self.p.spans[0].id);
        let (x, y) = self.grab(&a).at;
        let g = Gesture::Move { grabbed: 0.0 };
        self.press(&format!("press {} without moving", a.id), (x, y), &g, &a.id)?;
        self.release((x, y));
        self.expect(&format!("release {} where it went down", a.id), None)?;
        self.press(&format!("press {} again", a.id), (x, y), &g, &a.id)?;
        let nudge = self.shifted((x, y), 2.0);
        self.pointer_to(nudge);
        self.expect(&format!("move {} 2 points", a.id), None)?;
        self.release(nudge);
        self.expect(
            &format!("release {} 2 points from where it went down", a.id),
            None,
        )
    }

    fn moves(&mut self) -> Result<(), PatternError> {
        let a = self.p.spans[0].id.clone();
        let before = self.find(&a);
        let s = before.clone();
        let (x, y) = self.grab(&s).at;
        self.grips_clear("press the first span", &s, (x, y))?;
        let grabbed = self.value_at(s.track, (x, y)) - s.start;
        let to = self.shifted((x, y), self.points_for(s.track, 1.4 * self.p.step));
        let g = Gesture::Move { grabbed };
        let name = format!("{a} along");
        self.press(&format!("press {name}"), (x, y), &g, &a)?;
        self.draft = Some(Draft {
            spans: self.held.clone(),
            moved: false,
        });
        let first = lerp((x, y), to, READ_FRACTIONS[0]);
        self.pointer_to(first);
        self.sample(&g, &s, first);
        self.expect(&format!("drag {name} part of the way"), None)?;
        let forward = self.arrows().forward;
        self.key_on(&a, forward, PLAIN)?;
        self.pointer_to(to);
        self.sample(&g, &s, to);
        self.expect(&format!("drag {name} the whole way"), None)?;
        let heard = self.model_release(&g, &a);
        self.release(to);
        self.expect(&format!("release {name}"), heard)?;
        self.fixture("a drag moves the first span along", self.find(&a) != before)?;
        self.move_by(&a, 0.0, Some(1))?;
        self.fixture(
            "a drag moves the first span to the second track",
            self.find(&a).track == 1,
        )?;
        self.move_by(&a, -1.4, Some(0))?;
        self.fixture("a drag moves the first span back", self.find(&a).track == 0)?;
        self.move_onto_the_line_after_its_track(&a)?;
        self.run.check(
            "a drag to the line between the first two tracks leaves the span on the first",
            0,
            self.find(&a).track,
        )
    }

    fn move_onto_the_line_after_its_track(&mut self, id: &str) -> Result<(), PatternError> {
        let s = self.find(id);
        let (x, y) = self.grab(&s).at;
        let name = format!("{id} onto the line after its track");
        self.grips_clear(&format!("press {name}"), &s, (x, y))?;
        let span = |[x, y, w, h]: Rect4| match self.p.axis {
            Axis::Y => (x, x + w),
            Axis::X => (y, y + h),
        };
        let (a, b) = (span(self.boxes[s.track]), span(self.boxes[s.track + 1]));
        let line = match a.1 <= b.0 {
            true => (a.1 + b.0) / 2.0,
            false => (b.1 + a.0) / 2.0,
        };
        let to = match self.p.axis {
            Axis::Y => (line, y),
            Axis::X => (x, line),
        };
        let g = Gesture::Move {
            grabbed: self.value_at(s.track, (x, y)) - s.start,
        };
        self.fixture(
            &format!("{name}: the pointer ends as near the next track"),
            self.track_at(to) == s.track,
        )?;
        self.drag(&name, g, &s, (x, y), to)
    }

    fn resizes(&mut self) -> Result<(), PatternError> {
        let a = self.p.spans[0].id.clone();
        self.focus_before()?;
        let before = self.find(&a);
        self.resize_to(&a, Edge::End, None, 1.4)?;
        self.fixture(
            "a drag of its end edge resizes the first span",
            self.find(&a) != before,
        )?;
        let before = self.find(&a);
        self.resize_to(&a, Edge::Start, None, -1.4)?;
        self.fixture(
            "a drag of its start edge resizes the first span",
            self.find(&a) != before,
        )?;
        self.resize_past_the_other_edge(&a, Edge::Start)?;
        self.resize_past_the_other_edge(&a, Edge::End)
    }

    fn limits(&mut self) -> Result<(), PatternError> {
        let a = self.p.spans[0].id.clone();
        let (min, max) = (self.p.min, self.p.max);
        self.move_past(&a, max)?;
        self.run.check(
            "a drag to the track's end stops at max",
            max,
            self.find(&a).end,
        )?;
        self.resize_to(&a, Edge::Start, Some(min), 0.0)?;
        let s = self.find(&a);
        let longest = min.max(s.end - self.longest());
        self.run.check(
            "its start edge stops at min or the greatest size",
            longest,
            s.start,
        )?;
        self.resize_to(&a, Edge::Start, Some(max), 0.0)?;
        let s = self.find(&a);
        self.run.check(
            "its start edge stops at the least size",
            s.end - self.least(),
            s.start,
        )?;
        self.move_past(&a, min)?;
        self.run.check(
            "a drag to the track's start stops at min",
            min,
            self.find(&a).start,
        )?;
        self.resize_to(&a, Edge::End, Some(max), 0.0)?;
        let s = self.find(&a);
        let longest = max.min(s.start + self.longest());
        self.run.check(
            "its end edge stops at max or the greatest size",
            longest,
            s.end,
        )?;
        self.resize_to(&a, Edge::End, Some(min), 0.0)?;
        let s = self.find(&a);
        self.run.check(
            "its end edge stops at the least size",
            s.start + self.least(),
            s.end,
        )?;
        let arrows = self.arrows();
        self.focus_span(&a)?;
        self.key_on(&a, arrows.back.clone(), SHIFT)?;
        self.key_on(&a, arrows.forward.clone(), SHIFT)?;
        self.key_on(&a, arrows.back.clone(), PLAIN)
    }

    fn move_past(&mut self, id: &str, value: f64) -> Result<(), PatternError> {
        let s = self.find(id);
        let (x, y) = self.grab(&s).at;
        self.grips_clear(&format!("press {id}"), &s, (x, y))?;
        let grabbed = self.value_at(s.track, (x, y)) - s.start;
        let along = self.along(s.track, value);
        let past = self.points_for(s.track, (value - s.start).signum() * self.p.step / 2.0);
        let across = self.across_middle(self.placed(id));
        let to = self.shifted(self.point(along, across), past);
        let name = format!("{id} past {value}");
        self.drag(&name, Gesture::Move { grabbed }, &s, (x, y), to)
    }

    fn onto_another(&mut self) -> Result<(), PatternError> {
        let a = self.find(&self.p.spans[0].id);
        let b = self.find(&self.p.spans[1].id);
        let (x, y) = self.grab(&a).at;
        self.grips_clear("press the first span", &a, (x, y))?;
        let grabbed = self.value_at(a.track, (x, y)) - a.start;
        let middle = (b.start + b.end) / 2.0;
        let across = self.across_middle(self.placed(&b.id));
        let to = self.point(self.along(b.track, middle), across);
        let g = Gesture::Move { grabbed };
        let target = self.next(&g, &a, to);
        let overlaps = !free(&replaced(&self.held, &target), &target);
        self.fixture(
            "the drag onto the second span ends over it",
            overlaps && target.track == b.track,
        )?;
        let name = format!("{} onto {}", a.id, b.id);
        self.drag(&name, g, &a, (x, y), to)?;
        let landed = self.find(&a.id) == target;
        let words = match self.p.overlap {
            true => "with overlap on, the drag lands on the second span",
            false => "with overlap off, the drag stops short of the second span",
        };
        self.run.check(words, self.p.overlap, landed)
    }

    fn new_id(&self) -> String {
        format!("{}{}", self.p.drawn_id, self.draws + 1)
    }

    fn drawn_base(&self, track: usize, at: f64) -> Held {
        Held {
            id: self.new_id(),
            title: self.p.drawn_title.clone(),
            track,
            start: at,
            end: at + self.p.step,
            enabled: true,
        }
    }

    fn empty_at(&mut self, step: &str, track: usize, v: f64) -> Result<(), PatternError> {
        let empty = (self.held.iter()).all(|s| s.track != track || v < s.start || v >= s.end);
        self.fixture(&format!("{step}: the press lands on no span"), empty)
    }

    fn draw(&mut self, from: f64, by: f64) -> Result<(), PatternError> {
        let last = self.p.tracks.len() - 1;
        let name = format!("a draw from {from} by {by} steps");
        self.empty_at(&name, last, from)?;
        let across = self.across_middle(self.boxes[last]);
        let start = self.point(self.along(last, from), across);
        let to = self.shifted(start, self.points_for(last, by * self.p.step));
        let at = self.snap(self.value_at(last, start), f64::floor);
        let base = self.drawn_base(last, at);
        self.drag(&name, Gesture::Draw { track: last, at }, &base, start, to)
    }

    fn draws(&mut self) -> Result<(), PatternError> {
        let made = self.draws;
        self.draw(self.between_lines(0.05), 2.0)?;
        self.fixture(
            "a drag on the last track draws a span",
            self.draws == made + 1,
        )?;
        let last = self.p.tracks.len() - 1;
        let v = self.between_lines(0.5);
        self.empty_at("a click on the last track", last, v)?;
        let across = self.across_middle(self.boxes[last]);
        let point = self.point(self.along(last, v), across);
        let at = self.snap(self.value_at(last, point), f64::floor);
        let base = self.drawn_base(last, at);
        self.press(
            "press the last track",
            point,
            &Gesture::Draw { track: last, at },
            &base.id,
        )?;
        self.release(point);
        let heard = self.click_draws(base, at);
        self.expect("release the last track where it went down", heard)?;
        self.click_with_a_nudge(self.between_lines(0.7))?;
        self.draw(self.between_lines(0.85), -1.6)
    }

    fn click_with_a_nudge(&mut self, v: f64) -> Result<(), PatternError> {
        let last = self.p.tracks.len() - 1;
        let name = "a press on the last track moved 2 points";
        self.empty_at(name, last, v)?;
        let across = self.across_middle(self.boxes[last]);
        let point = self.point(self.along(last, v), across);
        let at = self.snap(self.value_at(last, point), f64::floor);
        let base = self.drawn_base(last, at);
        let g = Gesture::Draw { track: last, at };
        self.press(&format!("press {name}"), point, &g, &base.id)?;
        let nudge = self.shifted(point, 2.0);
        self.pointer_to(nudge);
        self.expect(&format!("move {name}"), None)?;
        self.release(nudge);
        let heard = self.click_draws(base, at);
        self.expect(&format!("release {name}, a click"), heard)
    }

    fn click_draws(&mut self, base: Held, at: f64) -> Option<String> {
        let size = self.p.size?;
        let span = self.fit(
            Held {
                end: at + size,
                ..base
            },
            Keep::Size,
        );
        let next = replaced(&self.held, &span);
        (self.allowed(&next, &span) && !self.refusing).then(|| {
            self.held = next;
            self.draws += 1;
            self.message(Act::Draw, &span)
        })
    }

    fn cancels(&mut self) -> Result<(), PatternError> {
        let a = self.p.spans[0].id.clone();
        for cancel in ["Escape", "a window blur"] {
            let s = self.find(&a);
            let (x, y) = self.grab(&s).at;
            let grabbed = self.value_at(s.track, (x, y)) - s.start;
            let way = match s.end + 2.0 * self.p.step <= self.p.max {
                true => 1.4,
                false => -1.4,
            };
            let to = self.shifted((x, y), self.points_for(s.track, way * self.p.step));
            let g = Gesture::Move { grabbed };
            let name = format!("{a} before {cancel}");
            self.grips_clear(&format!("press {name}"), &s, (x, y))?;
            self.press(&format!("press {name}"), (x, y), &g, &a)?;
            self.draft = Some(Draft {
                spans: self.held.clone(),
                moved: false,
            });
            self.pointer_to(to);
            self.sample(&g, &s, to);
            self.expect(&format!("drag {name}"), None)?;
            self.draft = None;
            let step = format!("{cancel} puts {a} back");
            match cancel {
                "Escape" => self.escape(),
                _ => {
                    self.run.blur_window(&step)?;
                    self.run.rt.window_focus(true);
                    self.run.rt.frame(FRAME);
                }
            }
            let words = format!("Put back {}.", self.label(&s));
            self.expect(&step, Some(words))?;
            self.release(to);
            self.expect(&format!("the release after {cancel}"), None)?;
        }
        let last = self.p.tracks.len() - 1;
        let from = self.between_lines(0.3);
        self.empty_at("a draw before Escape", last, from)?;
        let across = self.across_middle(self.boxes[last]);
        let start = self.point(self.along(last, from), across);
        let to = self.shifted(start, self.points_for(last, 1.6 * self.p.step));
        let at = self.snap(self.value_at(last, start), f64::floor);
        let base = self.drawn_base(last, at);
        let g = Gesture::Draw { track: last, at };
        self.press("press the last track before Escape", start, &g, &base.id)?;
        self.draft = Some(Draft {
            spans: self.held.clone(),
            moved: false,
        });
        self.pointer_to(to);
        self.sample(&g, &base, to);
        self.expect("draw on the last track before Escape", None)?;
        self.draft = None;
        self.escape();
        self.expect("Escape drops the drawn span", None)?;
        self.release(to);
        self.expect("the release after Escape draws nothing", None)
    }

    fn escape(&mut self) {
        let escape = KeyEvent {
            key: Key::Escape,
            mods: PLAIN,
        };
        self.run.rt.key(escape);
        self.run.rt.frame(FRAME);
    }

    fn in_one_frame(&mut self) -> Result<(), PatternError> {
        let a = self.p.spans[0].id.clone();
        let s = self.find(&a);
        let (x, y) = self.grab(&s).at;
        let grabbed = self.value_at(s.track, (x, y)) - s.start;
        let way = match s.end + 2.0 * self.p.step <= self.p.max {
            true => 1.4,
            false => -1.4,
        };
        let to = self.shifted((x, y), self.points_for(s.track, way * self.p.step));
        let g = Gesture::Move { grabbed };
        self.grips_clear("a press, move and release in one frame", &s, (x, y))?;
        self.run.rt.pointer_move(x, y);
        self.run.rt.pointer_down(x, y);
        self.run.rt.pointer_move(to.0, to.1);
        self.run.rt.pointer_up(to.0, to.1);
        self.run.rt.frame(FRAME);
        self.focus_on(Some(&self.key_of(&a)), Ring::Hidden);
        self.draft = Some(Draft {
            spans: self.held.clone(),
            moved: false,
        });
        self.sample(&g, &s, to);
        let heard = self.model_release(&g, &a);
        self.fixture(
            "a press, move and release in one frame moves the span",
            heard.is_some(),
        )?;
        self.expect("press, move and release in one frame", heard)
    }

    fn ax_click(&mut self, step: &str, key: &str) -> Result<(), PatternError> {
        let done = self.run.rt.accessibility_action(key, Ak::Click, None);
        self.run
            .check(&format!("{step}: whether {key} takes it"), true, done)?;
        self.run.rt.frame(FRAME);
        self.expect(step, None)
    }

    fn refused(&mut self) -> Result<(), PatternError> {
        let refuse = self.p.refuse_key.clone();
        self.ax_click("turn the app's refusal on", &refuse)?;
        self.refusing = true;
        let a = self.p.spans[0].id.clone();
        let arrows = self.arrows();
        self.focus_span(&a)?;
        self.key_on(&a, arrows.forward.clone(), PLAIN)?;
        self.key_on(&a, arrows.back.clone(), SHIFT)?;
        self.key_on(&a, Key::Delete, PLAIN)?;
        let s = self.find(&a);
        let way = match s.end + 2.0 * self.p.step <= self.p.max {
            true => 1.4,
            false => -1.4,
        };
        self.move_by(&a, way, None)?;
        self.draw(self.between_lines(0.3), 1.6)?;
        self.refusing = false;
        self.ax_click("turn the app's refusal off", &refuse)
    }

    fn deletes(&mut self) -> Result<(), PatternError> {
        let a = self.p.spans[0].id.clone();
        self.focus_span(&a)?;
        self.key_on(&a, Key::Delete, PLAIN)?;
        let b = self.p.spans[1].id.clone();
        self.focus_span(&b)?;
        self.key_on(&b, Key::Backspace, PLAIN)?;
        let drawn = format!("{}1", self.p.drawn_id);
        self.focus_span(&drawn)?;
        self.key_on(&drawn, Key::Delete, PLAIN)
    }
}

fn said_politely(tree: &Value) -> bool {
    all(tree, |n| n["role"] == "status" && n.get("key").is_none())
        .first()
        .is_some_and(|n| states(n).contains(&"live-polite"))
}
