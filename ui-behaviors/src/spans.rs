//! Ranges laid on tracks, as events in a week calendar's days, bars in a Gantt chart's rows, clips
//! on a video editor's layers or bookings on a room's timeline, as vercel's `createSpans`
//! (`packages/core/src/foundation/direct-manipulation/spans.ts`). A drag on an empty stretch of a
//! track draws a span, a drag on a span moves it along its track and to other tracks, and a drag
//! on one of its edges resizes it. A pointer drag changes a [`Draft`] that the host draws, and
//! only the drop hands the app one [`Change`]. From the keyboard each arrow changes the span at
//! once, as a slider's arrows do.
//!
//! No WAI-ARIA pattern covers ranges on tracks. The keys follow vercel, on a focused span:
//!
//! - The arrows along the axis move the span by [`Options::step`], keeping its size, and with
//!   Shift they move its end, keeping its start. The arrows across the axis move it to the track
//!   before or after its own in the tracks' order, at the same start and end. Shift with them
//!   does nothing. Delete and Backspace delete it.
//! - The axis is [`Axis::Y`], down as a calendar's days run, or [`Axis::X`], across as a Gantt
//!   chart's rows run. Right to left swaps the arrows across on [`Axis::Y`] and the arrows along
//!   on [`Axis::X`].
//! - A key with Alt, ⌘ or Control isn't the spans'. Neither is a key on a disabled span, or a key
//!   while a pointer drags a span.
//!
//! The pointer follows vercel too:
//!
//! - A press on an empty stretch of a track draws a span from the step it falls in, once the
//!   pointer travels [`THRESHOLD`] points. The app names the new span ([`Spans::press_track`]).
//!   Without a name, nothing is drawn. A click there, released before the threshold, makes a span
//!   [`Options::size`] long, when that is set.
//! - A press on a span moves it, by where the pointer holds it, along its track and to the track
//!   under the pointer. That is the track whose box holds the pointer across the axis, else the
//!   nearest.
//! - A press on one of a span's edges ([`Edge`]) resizes it from that edge.
//! - Every value a drag makes snaps to the grid of the step from [`Options::min`]. Then it fits
//!   inside [`Options::min`] and [`Options::max`], [`Options::min_size`] and
//!   [`Options::max_size`], as vercel's `fit` does. The range wins over the grid, so a span moved
//!   against an end of the range stops at that end, off the grid. The range and
//!   [`Options::max_size`] win over [`Options::min_size`], so a span drawn up to an end of the
//!   range can be shorter than [`Options::min_size`]. With [`Options::overlap`] off, a drag stops
//!   where it would overlap another span on its track, and a key or a change from code that
//!   would overlap changes nothing.
//! - A release commits what the last move showed, as one [`Change`]. A press released before the
//!   threshold commits nothing but the click above. A cancel commits nothing, and for a move or a
//!   resize that started, its [`Ending::PutBack`] says the span went back. Once the app removed
//!   the span, a cancel says nothing, as vercel's release says nothing then.
//!
//! What a reader hears for each change is a [`Message`]. The host words it, as vercel's
//! `spansMessage` does in English: "Added Standup, Atlas, 10:30 to 12:00." for a drawn span,
//! "Deleted …" for a deleted one, "Put back …" for a cancelled drag, and the label alone for a
//! move or a resize. Vercel says it politely.
//!
//! The app owns the spans, as a [`Timeline`]. It lists its spans in order, each with a key, a
//! track and a range. The machine keeps keys and the drag's draft only, and reads the timeline on
//! every call. The app may change its spans while a pointer drags. The draft then shows the spans
//! the app holds with the dragged one where the drag put it, as vercel's draft does, and ends for
//! good when the app removes the dragged span or puts another where the dragged one would overlap
//! it.
//!
//! [`stack_spans`] gives each span its lane among the spans it overlaps on its track, so
//! overlapping events share their day's width, and [`is_span_free`] says whether a span overlaps
//! no other on its track. Spans that only touch don't overlap.
//!
//! # Differences from vercel
//!
//! - The draft lives here, and [`Spans::draft`] and [`Spans::shown`] give it for the host to
//!   draw. A drop hands the app a [`Change`] at once, and the draft ends there. Vercel keeps the
//!   draft in the primitive's state until a controlled value arrives.
//! - A [`Change`] holds the one span that changes. Vercel's `set` gets every span. The app
//!   applies it in one change either way.
//! - The draft rebases at each call on the timeline as it is then. Two changes between calls
//!   rebase as one, and a read between a change and the next call that takes `&mut self` shows
//!   the change without ending the draft for good. Vercel rebases at each change to its state.
//! - The app names a drawn span with a key only. Vercel's `create` returns the whole span, which
//!   could name another track; its range is replaced either way.
//! - The host passes each track's box ([`Rect`]) in the pointer's coordinates, in the order the
//!   arrows across go through the tracks. Vercel reads each bound element's
//!   `getBoundingClientRect`, and its `tracks` option gives the arrows' order, by default the
//!   tracks in document order. A track whose box the host doesn't pass takes no drag, and a press
//!   on it reads [`Options::min`], as vercel's `valueAt` reads it for a track with no element.
//!   Of two tracks as near the pointer, the first passed wins. Vercel's first bound wins.
//! - The threshold is a distance ([`THRESHOLD`]). Vercel's waits for 3 points along either axis.
//! - The host handles the pointer's events, such as capture, pointer types, buttons and an event
//!   already handled. Escape ends a drag through [`Spans::end`] with [`DragEnd::Cancel`].
//!   Vercel's drag listens for Escape itself once it has started. A press while a drag is open
//!   cancels that drag first, and says so for a move or a resize that started, as vercel's drag
//!   session does for a second press of the same pointer type. Vercel refuses a press of another
//!   type, such as a touch during a mouse drag.
//! - A cancel once the app removed the dragged span says nothing. Vercel's Escape then still says
//!   "Put back" with the span as it was at the press.
//! - A key in a text field inside the span is the host's to keep from the spans. Vercel passes
//!   on keys whose target is an input, a text area, a select or editable content.
//! - Vercel's `spanStyle`, its CSS and custom properties, the `data-span-id`, `data-dragging`,
//!   `data-resizing` and `data-drawing` attributes, the `data-span-edge` lookup and `keepFocus`
//!   need a browser and are left out. The host places each span from its range and lane, finds
//!   the edge a press is on, and keeps focus on a span a key moves to another track
//!   ([`Outcome::focus`]).
//! - Vercel's auto-scroll near a scroll area's edge is the host's. Its speed is
//!   [`crate::drag::edge_velocity`]. Vercel finds the target again under a pointer the scroll
//!   moved, which a host that scrolls does with another [`Spans::drag_to`].
//! - [`Spans::value_at`] reads a point on a track's box, as vercel's `valueAt` does on a track's
//!   element.
//! - [`stack_spans`] sorts a span whose start or end is NaN after every number. Vercel's
//!   comparison leaves such a span's place to the engine's sort.
//! - Options are values set with [`Spans::set_options`]. Vercel reads each option's function at
//!   each use.
//!
//! Every value follows vercel's arithmetic, JavaScript's `Math.round`, `toPrecision(15)` and
//! `toFixed` included, so a step such as `0.1` snaps as vercel snaps it. A step that isn't above 0
//! leaves values off any grid and moves no arrow, as in vercel.
//!
//! A key, a press, a pointer move and a release each cost O(n) in the spans plus O(t) in the
//! tracks, and so do [`Spans::draft`] and [`Spans::shown`]. [`stack_spans`] costs O(n log n) plus
//! O(n) for each lane a track needs at once, so O(n²) where every span on a track overlaps every
//! other, as vercel's `stackSpans` does. A `Spans` is `Send` and `Sync` exactly when its key and
//! its track are both.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::fmt::Debug;
use std::hash::Hash;

use crate::drag::{DragEnd, DragId, DragMove, DragOutcome, DragSession, THRESHOLD};
use crate::geometry::{Point, Rect};
use crate::number::decimals_of;
use crate::{Collection, Item, KeyName, KeyPress, LayoutDirection};

/// A range on a track, from `start` to `end` in the track's own units, such as minutes from
/// midnight, as vercel's `Span` without its id.
#[derive(Clone, Debug, PartialEq)]
pub struct Span<T> {
    /// The track it lies on.
    pub track: T,
    /// Where it starts.
    pub start: f64,
    /// Where it ends.
    pub end: f64,
}

impl<T> Span<T> {
    /// From `start` to `end` on `track`.
    pub const fn new(track: T, start: f64, end: f64) -> Self {
        Span { track, start, end }
    }
}

/// The direction tracks run, as vercel's `axis`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Axis {
    /// Across, left to right, as a Gantt chart's rows run (vercel's `x`). Right to left runs them
    /// from the right.
    X,
    /// Down, as a calendar's days run (vercel's `y`). The default.
    #[default]
    Y,
}

/// What changed a span, as vercel's `SpanAction`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    /// A drag on an empty stretch of a track, or a click there, drew it.
    Draw,
    /// A drag, a key or the app moved it.
    Move,
    /// A drag on an edge, or Shift with an arrow, resized it.
    Resize,
    /// Delete, Backspace or the app deleted it.
    Delete,
}

/// Why the spans changed, as vercel's `SpansReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// A pointer dropped a span, or clicked an empty stretch of a track (vercel's `drag`).
    Drag,
    /// An arrow moved or resized a span (vercel's `move-key`).
    MoveKey,
    /// Delete or Backspace deleted a span (vercel's `remove-press`).
    RemovePress,
    /// The app changed it through [`Spans::update`] or [`Spans::remove`] (vercel's
    /// `imperative`).
    Imperative,
}

/// The edge of a span a press resizes it from, as vercel's `data-span-edge`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Edge {
    /// The edge at its start.
    Start,
    /// The edge at its end.
    End,
}

/// What a press was on ([`Spans::pressed`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target<K, T> {
    /// An empty stretch of this track, which draws.
    Track(T),
    /// This span, which moves.
    Span(K),
    /// An edge of this span, which resizes it.
    Edge(K, Edge),
}

/// How spans snap, stay in range and overlap, as vercel's `SpansOptions`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    /// Where tracks start, in their units. Default: 0.
    pub min: f64,
    /// Where tracks end. Default: 100.
    pub max: f64,
    /// What every start and end a drag makes snaps to, and what the arrows move by. Default: 1.
    pub step: f64,
    /// The shortest a drawn or resized span can be, where an end of the range and
    /// [`Options::max_size`] leave room. `None`, or a value below the step, is the step.
    pub min_size: Option<f64>,
    /// The longest a span can be. `None` is the whole track.
    pub max_size: Option<f64>,
    /// The direction tracks run. Default: [`Axis::Y`].
    pub axis: Axis,
    /// Whether spans on one track can overlap. When they can't, a drag stops where it would, and
    /// a key or a change from code that would changes nothing. Default: `true`.
    pub overlap: bool,
    /// How long a span a click on an empty stretch of a track makes. `None` makes none.
    pub size: Option<f64>,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            min: 0.0,
            max: 100.0,
            step: 1.0,
            min_size: None,
            max_size: None,
            axis: Axis::Y,
            overlap: true,
            size: None,
        }
    }
}

/// The app's spans, each with a key, a track and a range. [`Collection::disabled`] is vercel's
/// `disabled`. A disabled span takes no key and no drag.
///
/// For a `Vec<T>` or `[T]`, implement [`Ranged`] on `T` instead.
pub trait Timeline: Collection {
    /// A track's identity, such as a room or a day. Cheap to clone and compare.
    type Track: Clone + Eq + Hash + Debug;

    /// Where the span at `index` lies.
    fn span(&self, index: usize) -> Span<Self::Track>;
}

/// One span of a plain `Vec<T>` or `[T]`, which then is a [`Timeline`] with no conversion.
pub trait Ranged: Item {
    /// A track's identity, as [`Timeline::Track`].
    type Track: Clone + Eq + Hash + Debug;

    /// Where the span lies.
    fn span(&self) -> Span<Self::Track>;
}

impl<R: Ranged> Timeline for [R] {
    type Track = R::Track;

    fn span(&self, index: usize) -> Span<R::Track> {
        self[index].span()
    }
}

impl<R: Ranged> Timeline for Vec<R> {
    type Track = R::Track;

    fn span(&self, index: usize) -> Span<R::Track> {
        self[index].span()
    }
}

/// Each span of `timeline` with its key, in order, for [`stack_spans`] and [`is_span_free`].
/// O(n).
pub fn spans_of<B: Timeline + ?Sized>(timeline: &B) -> Vec<(B::Key, Span<B::Track>)> {
    (0..timeline.len())
        .map(|i| (timeline.key(i), timeline.span(i)))
        .collect()
}

/// Where a span sits beside the spans it overlaps on its track, as vercel's `stackSpans` gives
/// it. It is lane `lane` of `lanes`, counting from 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lane {
    /// Its lane.
    pub lane: usize,
    /// How many lanes the spans it overlaps share, directly or through others.
    pub lanes: usize,
}

/// Each span's lane among the spans it overlaps on its track, as vercel's `stackSpans`, so
/// overlapping events share their day's width. Spans that only touch don't overlap. On each
/// track the spans go by start, and the longer first of two that start together. Each takes the
/// first lane free at its start. Spans that overlap one another, directly or through others,
/// share a lane count. A key listed twice keeps its last span's lane. O(n log n) plus O(n) for
/// each lane a track needs at once, so O(n²) where every span on a track overlaps every other.
pub fn stack_spans<K, T>(spans: &[(K, Span<T>)]) -> HashMap<K, Lane>
where
    K: Clone + Eq + Hash,
    T: Eq + Hash,
{
    let mut result: HashMap<K, Lane> = HashMap::with_capacity(spans.len());
    let mut order: Vec<&T> = Vec::new();
    let mut by_track: HashMap<&T, Vec<&(K, Span<T>)>> = HashMap::new();
    for entry in spans {
        let track = &entry.1.track;
        let list = by_track.entry(track).or_insert_with(|| {
            order.push(track);
            Vec::new()
        });
        list.push(entry);
    }
    for track in order {
        let mut list = by_track.remove(track).unwrap_or_default();
        list.sort_by(|(_, a), (_, b)| {
            ascending(a.start, b.start).then_with(|| ascending(b.end, a.end))
        });
        let mut group: Vec<&K> = Vec::new();
        let mut lanes: Vec<f64> = Vec::new();
        let mut group_end = f64::NEG_INFINITY;
        for (key, span) in list {
            if span.start >= group_end {
                close(&mut result, &mut group, &mut lanes);
            }
            let lane = match lanes.iter().position(|&end| end <= span.start) {
                Some(lane) => {
                    lanes[lane] = span.end;
                    lane
                }
                None => {
                    lanes.push(span.end);
                    lanes.len() - 1
                }
            };
            result.insert(key.clone(), Lane { lane, lanes: 0 });
            group.push(key);
            let so_far = match group_end == f64::NEG_INFINITY {
                true => span.end,
                false => group_end,
            };
            group_end = js_max(so_far, span.end);
        }
        close(&mut result, &mut group, &mut lanes);
    }
    result
}

fn close<K: Eq + Hash>(result: &mut HashMap<K, Lane>, group: &mut Vec<&K>, lanes: &mut Vec<f64>) {
    for key in group.drain(..) {
        if let Some(lane) = result.get_mut(key) {
            lane.lanes = lanes.len();
        }
    }
    lanes.clear();
}

fn ascending(a: f64, b: f64) -> Ordering {
    match (a.is_nan(), b.is_nan()) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        (false, false) => a.partial_cmp(&b).unwrap_or(Ordering::Equal),
    }
}

/// Whether `span`, keyed `key`, overlaps no other span of `spans` on its track, as vercel's
/// `isSpanFree`. Spans that only touch don't overlap, and a span keyed `key` is skipped. O(n).
pub fn is_span_free<K: PartialEq, T: PartialEq>(
    spans: &[(K, Span<T>)],
    key: &K,
    span: &Span<T>,
) -> bool {
    spans
        .iter()
        .all(|(other_key, other)| frees(other_key, other, key, span))
}

fn frees<K: PartialEq, T: PartialEq>(
    other_key: &K,
    other: &Span<T>,
    key: &K,
    span: &Span<T>,
) -> bool {
    other_key == key
        || other.track != span.track
        || other.end <= span.start
        || other.start >= span.end
}

/// The spans as a pointer drags them, as vercel's `SpansDraft`, for the host to draw. Span `key`
/// shows at `span`, and every other span where the app holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct Draft<K, T> {
    /// The span the pointer draws, moves or resizes. A drawn span's key is the one the app gave
    /// [`Spans::press_track`], which the app's spans don't hold yet.
    pub key: K,
    /// What the pointer does to it, as vercel's `action`.
    pub action: Action,
    /// Where it shows now. `None` until a move the drag takes, so a drawn span shows nothing yet
    /// and a moved or resized one shows where the app holds it.
    pub span: Option<Span<T>>,
}

/// A change for the app to take or refuse, in one step, as vercel's `set` gets it.
#[derive(Clone, Debug, PartialEq)]
pub struct Change<K, T> {
    /// The span that changes.
    pub key: K,
    /// What changes it. A [`Action::Draw`] adds the span, a [`Action::Delete`] removes it, and
    /// the others put it at [`Change::span`].
    pub action: Action,
    /// Where it lies after the change, or for a delete where it lay.
    pub span: Span<T>,
    /// Why it changes.
    pub reason: Reason,
}

impl<K: Clone, T: Clone> Change<K, T> {
    /// What a reader hears once the app takes the change.
    pub fn message(&self) -> Message<K, T> {
        let kind = match self.action {
            Action::Draw => Heard::Draw,
            Action::Move => Heard::Move,
            Action::Resize => Heard::Resize,
            Action::Delete => Heard::Delete,
        };
        Message {
            kind,
            key: self.key.clone(),
            span: self.span.clone(),
        }
    }
}

/// What a [`Message`] says happened, as vercel's `SpansMessage` type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heard {
    /// A span was drawn. Vercel's English is "Added " and the label.
    Draw,
    /// A span moved. Vercel's English is the label alone.
    Move,
    /// A span was resized. Vercel's English is the label alone.
    Resize,
    /// A span was deleted. Vercel's English is "Deleted " and the label.
    Delete,
    /// A drag put its span back (vercel's `cancel`). Vercel's English is "Put back " and the
    /// label.
    Cancel,
}

/// What a reader hears, as data, as vercel's `SpansMessage`. The host words it from the span's
/// label and says it politely, as vercel's `announce` does.
#[derive(Clone, Debug, PartialEq)]
pub struct Message<K, T> {
    /// What happened.
    pub kind: Heard,
    /// The span it happened to.
    pub key: K,
    /// Where the span lies now, where it lay before a delete, or where a cancelled drag put it
    /// back, which names it.
    pub span: Span<T>,
}

/// What a key did ([`Spans::on_key`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome<K, T> {
    /// The key was the spans', so the host stops it there, unless the app refuses a delete.
    /// [`Outcome::stops`] says.
    pub handled: bool,
    /// The change the key asks for. A key that leaves the span where it is, or that would
    /// overlap with [`Options::overlap`] off, asks for none.
    pub change: Option<Change<K, T>>,
    /// The span the host keeps focus on once the app takes the change, since it moved to
    /// another track, as vercel's `keepFocus`.
    pub focus: Option<K>,
}

impl<K, T> Default for Outcome<K, T> {
    fn default() -> Self {
        Outcome {
            handled: false,
            change: None,
            focus: None,
        }
    }
}

impl<K, T> Outcome<K, T> {
    /// Whether the host stops the key, once the app took the change or not (`took`). A delete
    /// stops it only when the app took it, as vercel's `keydown` returns its commit's result.
    pub fn stops(&self, took: bool) -> bool {
        let deletes = (self.change.as_ref()).is_some_and(|c| c.reason == Reason::RemovePress);
        self.handled && (took || !deletes)
    }
}

/// What a press did ([`Spans::press_track`], [`Spans::press_span`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Pressed<K, T> {
    /// The press's token, which [`Spans::drag_to`] and [`Spans::end`] take. `None` when the
    /// press starts nothing.
    pub id: Option<DragId>,
    /// What a reader hears for a drag the press cancelled, a move or a resize that had started.
    pub interrupted: Option<Message<K, T>>,
}

/// How a drag ended ([`Spans::end`]).
#[derive(Clone, Debug, PartialEq)]
pub enum Ending<K, T> {
    /// A release committed the last move, or a click drew a span.
    Change(Change<K, T>),
    /// A cancel put back a span whose move or resize had started.
    PutBack(Message<K, T>),
}

/// The parts of a span a change from code sets ([`Spans::update`]), as vercel's patch. The
/// others stay.
#[derive(Clone, Debug, PartialEq)]
pub struct Patch<T> {
    /// Its track.
    pub track: Option<T>,
    /// Its start.
    pub start: Option<f64>,
    /// Its end.
    pub end: Option<f64>,
}

impl<T> Default for Patch<T> {
    fn default() -> Self {
        Patch {
            track: None,
            start: None,
            end: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Keep {
    Start,
    End,
    Size,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Gesture {
    Draw { start: f64 },
    Move { grab: f64 },
    Resize(Edge),
}

impl Gesture {
    fn action(self) -> Action {
        match self {
            Gesture::Draw { .. } => Action::Draw,
            Gesture::Move { .. } => Action::Move,
            Gesture::Resize(_) => Action::Resize,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Grip<K, T> {
    on: Target<K, T>,
    key: K,
    gesture: Gesture,
    from: Span<T>,
    last_shown: Option<Span<T>>,
    ended_by_app: bool,
}

/// A timeline's drags and keys. It keeps the options and the pointer's press, if any. `K` is the
/// spans' key and `T` their track. The app's [`Timeline`] holds the spans, and every call reads it
/// as it is.
#[derive(Clone, Debug)]
pub struct Spans<K, T> {
    options: Options,
    drags: DragSession<Grip<K, T>, ()>,
}

impl<K: Clone + Eq + Hash, T: Clone + Eq + Hash> Default for Spans<K, T> {
    fn default() -> Self {
        Spans::new(Options::default())
    }
}

impl<K: Clone + Eq + Hash, T: Clone + Eq + Hash> Spans<K, T> {
    /// No press, snapping and keeping ranges as `options` say.
    pub fn new(options: Options) -> Self {
        Spans {
            options,
            drags: DragSession::with_slop(THRESHOLD).unwrap_or_default(),
        }
    }

    /// How spans snap, stay in range and overlap.
    pub fn options(&self) -> Options {
        self.options
    }

    /// Keys, presses and moves from now on use `options`. A drag keeps the span it captured.
    pub fn set_options(&mut self, options: Options) {
        self.options = options;
    }

    /// The open press's token, pending or dragging.
    pub fn drag_id(&self) -> Option<DragId> {
        self.drags.id()
    }

    /// What the open press is on, pending or dragging.
    pub fn pressed(&self) -> Option<&Target<K, T>> {
        self.drags.data().map(|grip| &grip.on)
    }

    /// The span a pointer drags and where it shows, as it rebases on `timeline`. `None` while no
    /// press has passed the threshold, and once the app removed the dragged span or put another
    /// where it would overlap. O(n) in the spans.
    pub fn draft<B>(&self, timeline: &B) -> Option<Draft<K, T>>
    where
        B: Timeline<Key = K, Track = T> + ?Sized,
    {
        let grip = self.drags.active_data()?;
        self.options.alive(grip, timeline).then(|| Draft {
            key: grip.key.clone(),
            action: grip.gesture.action(),
            span: grip.last_shown.clone(),
        })
    }

    /// The spans to draw, as vercel's `spans`. They are the app's, in order, with a dragged span
    /// where the drag shows it and a drawn one after them. O(n) in the spans.
    pub fn shown<B>(&self, timeline: &B) -> Vec<(K, Span<T>)>
    where
        B: Timeline<Key = K, Track = T> + ?Sized,
    {
        let mut spans = spans_of(timeline);
        let Some(Draft {
            key,
            action,
            span: Some(span),
        }) = self.draft(timeline)
        else {
            return spans;
        };
        match spans.iter_mut().find(|(k, _)| *k == key) {
            Some(entry) => entry.1 = span,
            None if action == Action::Draw => spans.push((key, span)),
            None => {}
        }
        spans
    }

    /// The value under `at` on a track whose box is `rect`, on the step's grid, as vercel's
    /// `valueAt`, for a hover line or a "new event at" menu. Along [`Axis::Y`] it counts from the
    /// top, and along [`Axis::X`] from the left, or from the right right to left. A point beyond
    /// the box reads the nearer end. A few operations.
    pub fn value_at(&self, rect: Rect, at: Point, dir: LayoutDirection) -> f64 {
        let options = self.options;
        options.snap(options.unsnapped_value_at(Some(rect), at, dir), js_round)
    }

    /// A key pressed on span `on`, with the window laid out `dir` and the tracks in `tracks`, in
    /// the order the arrows across go through them. The keys are the ones the module docs list,
    /// and each change commits at once. A key while a pointer drags a span isn't the spans'. O(n)
    /// in the spans plus O(t) in the tracks.
    pub fn on_key<B>(
        &self,
        timeline: &B,
        on: &K,
        press: &KeyPress<'_>,
        dir: LayoutDirection,
        tracks: &[T],
    ) -> Outcome<K, T>
    where
        B: Timeline<Key = K, Track = T> + ?Sized,
    {
        let Some(i) = timeline.index_of(on) else {
            return Outcome::default();
        };
        let mods = press.mods;
        if mods.alt || mods.primary || mods.secondary || self.draft(timeline).is_some() {
            return Outcome::default();
        }
        if timeline.disabled(i) {
            return Outcome::default();
        }
        let span = timeline.span(i);
        if matches!(press.key, KeyName::Delete | KeyName::Backspace) {
            return Outcome {
                handled: true,
                change: Some(Change {
                    key: on.clone(),
                    action: Action::Delete,
                    span,
                    reason: Reason::RemovePress,
                }),
                focus: None,
            };
        }
        let Some((action, next)) = self.keyed(&span, press, dir, tracks) else {
            return Outcome::default();
        };
        let handled = Outcome {
            handled: true,
            ..Outcome::default()
        };
        if next == span || !self.options.allowed(timeline, on, &next) {
            return handled;
        }
        let focus = (next.track != span.track).then(|| on.clone());
        Outcome {
            change: Some(Change {
                key: on.clone(),
                action,
                span: next,
                reason: Reason::MoveKey,
            }),
            focus,
            ..handled
        }
    }

    fn keyed(
        &self,
        span: &Span<T>,
        press: &KeyPress<'_>,
        dir: LayoutDirection,
        tracks: &[T],
    ) -> Option<(Action, Span<T>)> {
        let rtl = dir == LayoutDirection::RightToLeft;
        let (back, forward, before, after) = match (self.options.axis, rtl) {
            (Axis::Y, false) => (KeyName::Up, KeyName::Down, KeyName::Left, KeyName::Right),
            (Axis::Y, true) => (KeyName::Up, KeyName::Down, KeyName::Right, KeyName::Left),
            (Axis::X, false) => (KeyName::Left, KeyName::Right, KeyName::Up, KeyName::Down),
            (Axis::X, true) => (KeyName::Right, KeyName::Left, KeyName::Up, KeyName::Down),
        };
        let key = press.key;
        if key == back || key == forward {
            let step = self.options.step;
            let by = if key == forward { step } else { -step };
            return Some(match press.mods.shift {
                true => {
                    let resized = Span::new(span.track.clone(), span.start, span.end + by);
                    (Action::Resize, self.options.fit(resized, Keep::Start))
                }
                false => {
                    let moved = Span::new(span.track.clone(), span.start + by, span.end + by);
                    (Action::Move, self.options.fit(moved, Keep::Size))
                }
            });
        }
        if (key != before && key != after) || press.mods.shift {
            return None;
        }
        let at = tracks.iter().position(|t| *t == span.track);
        let at = at.map_or(-1, |at| at as isize);
        let to = at + if key == after { 1 } else { -1 };
        let track = usize::try_from(to).ok().and_then(|to| tracks.get(to))?;
        Some((Action::Move, Span::new(track.clone(), span.start, span.end)))
    }

    /// A pointer pressed an empty stretch of `track` at `at`, with each track's box in `tracks`.
    /// A press while a drag is open cancels that drag first. The press proposes a span from the
    /// step it falls in, one step long ([`Spans::proposal`]), and `create` names it with a new
    /// key, or returns `None` to draw nothing, as vercel's `create`. A key the timeline holds
    /// makes the drawn span take that span's place, as in vercel. Once the pointer travels
    /// [`THRESHOLD`] points the press draws ([`Spans::drag_to`]), and a release before that is a
    /// click ([`Spans::end`]). A press at a point that isn't finite starts nothing. O(n) in the
    /// spans plus O(t) in the tracks.
    pub fn press_track<B>(
        &mut self,
        timeline: &B,
        track: &T,
        tracks: &[(T, Rect)],
        at: Point,
        dir: LayoutDirection,
        create: impl FnOnce(&Span<T>) -> Option<K>,
    ) -> Pressed<K, T>
    where
        B: Timeline<Key = K, Track = T> + ?Sized,
    {
        let interrupted = self.interrupt(timeline);
        let Some(proposed) = self.proposal(track, tracks, at, dir) else {
            return Pressed {
                id: None,
                interrupted,
            };
        };
        let id = create(&proposed).and_then(|key| {
            let grip = Grip {
                on: Target::Track(track.clone()),
                key,
                gesture: Gesture::Draw {
                    start: proposed.start,
                },
                from: proposed,
                last_shown: None,
                ended_by_app: false,
            };
            Some(self.drags.begin(at, grip, ())?.id)
        });
        Pressed { id, interrupted }
    }

    /// The span a press on an empty stretch of `track` at `at` proposes, with each track's box in
    /// `tracks`. It is one step long, from the step the press falls in. [`Spans::press_track`]
    /// hands it to `create`. `None` at a point that isn't finite. O(t) in the tracks.
    pub fn proposal(
        &self,
        track: &T,
        tracks: &[(T, Rect)],
        at: Point,
        dir: LayoutDirection,
    ) -> Option<Span<T>> {
        if !at.is_finite() {
            return None;
        }
        let options = self.options;
        let value = options.unsnapped_value_at(box_of(tracks, track), at, dir);
        let start = options.snap(value, f64::floor);
        Some(Span::new(track.clone(), start, start + options.step))
    }

    /// A pointer pressed span `on` at `at`, on its edge `edge` or anywhere else on it, with each
    /// track's box in `tracks`. A press on an edge resizes the span from that edge, and any other
    /// press moves it, once the pointer travels [`THRESHOLD`] points. A press while a drag is
    /// open cancels that drag first, unless the timeline doesn't hold `on`. A disabled span takes
    /// no press, and neither does a press at a point that isn't finite. O(n) in the spans plus
    /// O(t) in the tracks.
    pub fn press_span<B>(
        &mut self,
        timeline: &B,
        on: &K,
        edge: Option<Edge>,
        tracks: &[(T, Rect)],
        at: Point,
        dir: LayoutDirection,
    ) -> Pressed<K, T>
    where
        B: Timeline<Key = K, Track = T> + ?Sized,
    {
        let Some(i) = timeline.index_of(on) else {
            return Pressed {
                id: None,
                interrupted: None,
            };
        };
        let interrupted = self.interrupt(timeline);
        if timeline.disabled(i) {
            return Pressed {
                id: None,
                interrupted,
            };
        }
        let span = timeline.span(i);
        let (gesture, target) = match edge {
            Some(edge) => (Gesture::Resize(edge), Target::Edge(on.clone(), edge)),
            None => {
                let rect = box_of(tracks, &span.track);
                let grab = self.options.unsnapped_value_at(rect, at, dir) - span.start;
                (Gesture::Move { grab }, Target::Span(on.clone()))
            }
        };
        let grip = Grip {
            on: target,
            key: on.clone(),
            gesture,
            from: span,
            last_shown: None,
            ended_by_app: false,
        };
        let id = self.drags.begin(at, grip, ()).map(|began| began.id);
        Pressed { id, interrupted }
    }

    /// The pointer of press `id` moved to `at`, with each track's box in `tracks`. Once past the
    /// threshold, the drag puts its span where the pointer is, unless that
    /// would overlap with [`Options::overlap`] off. The span then stays where the last move put
    /// it. A drawn span stays on its track, from where the press fell to the step the pointer
    /// reaches. A moved span keeps its size and goes to the track under the pointer. A resized
    /// span moves the pressed edge to the step nearest the pointer. O(n) in the spans plus O(t)
    /// in the tracks.
    pub fn drag_to<B>(
        &mut self,
        timeline: &B,
        id: DragId,
        at: Point,
        tracks: &[(T, Rect)],
        dir: LayoutDirection,
    ) where
        B: Timeline<Key = K, Track = T> + ?Sized,
    {
        let options = self.options;
        let grip = match self.drags.update(id, at) {
            DragMove::Ignored | DragMove::Pending => return,
            DragMove::Activated { data, .. } | DragMove::Moved { data, .. } => data,
        };
        if !options.alive(grip, timeline) {
            grip.ended_by_app = true;
            return;
        }
        let next = options.next(grip, at, tracks, dir);
        if options.allowed(timeline, &grip.key, &next) {
            grip.last_shown = Some(next);
        }
    }

    /// Press `id` ends, released with [`DragEnd::Commit`] or cancelled. A release after the
    /// threshold commits the span where the last move put it, even where it began, as vercel's
    /// drop does. A click on an empty stretch of a track, released before the threshold, draws a
    /// span [`Options::size`] long from where the press fell, unless that would overlap with
    /// [`Options::overlap`] off. A cancel of a move or a resize that started puts the span back
    /// and says so, unless the app removed the span. Every other end does nothing. O(n) in the
    /// spans.
    pub fn end<B>(&mut self, timeline: &B, id: DragId, end: DragEnd) -> Option<Ending<K, T>>
    where
        B: Timeline<Key = K, Track = T> + ?Sized,
    {
        match self.drags.end(id, end)? {
            DragOutcome::ReleasedBeforeSlop { data, .. } => self.click(timeline, data),
            DragOutcome::Cancelled {
                data, was_active, ..
            } => put_back(data, was_active, timeline).map(Ending::PutBack),
            DragOutcome::Committed { data, .. } => {
                if !self.options.alive(&data, timeline) {
                    return None;
                }
                let span = data.last_shown?;
                Some(Ending::Change(Change {
                    key: data.key,
                    action: data.gesture.action(),
                    span,
                    reason: Reason::Drag,
                }))
            }
        }
    }

    /// Ends the open press and puts its span back, as vercel's `cancel`. What a reader hears for
    /// a move or a resize that had started, unless the app removed the span. O(n) in the spans.
    pub fn cancel<B>(&mut self, timeline: &B) -> Option<Message<K, T>>
    where
        B: Timeline<Key = K, Track = T> + ?Sized,
    {
        self.interrupt(timeline)
    }

    /// Changes span `key` at once, as a form or a "Later" button does, as vercel's `update`.
    /// The span takes the parts `patch` sets and keeps the others. It then fits the range and the
    /// sizes, keeping its start when `patch` sets no start, its end when `patch` sets a start and
    /// no end, and its size when `patch` sets both. A disabled
    /// span changes too. `None` when the timeline doesn't hold `key`, or when the span would
    /// overlap with [`Options::overlap`] off. O(n) in the spans.
    pub fn update<B>(&self, timeline: &B, key: &K, patch: Patch<T>) -> Option<Change<K, T>>
    where
        B: Timeline<Key = K, Track = T> + ?Sized,
    {
        let span = timeline.span(timeline.index_of(key)?);
        let keep = match (patch.start, patch.end) {
            (None, _) => Keep::Start,
            (Some(_), None) => Keep::End,
            (Some(_), Some(_)) => Keep::Size,
        };
        let next = Span::new(
            patch.track.unwrap_or(span.track),
            patch.start.unwrap_or(span.start),
            patch.end.unwrap_or(span.end),
        );
        let next = self.options.fit(next, keep);
        self.options.allowed(timeline, key, &next).then(|| Change {
            key: key.clone(),
            action: Action::Move,
            span: next,
            reason: Reason::Imperative,
        })
    }

    /// Deletes span `key` at once, as vercel's `remove`. A disabled span too. `None` when the
    /// timeline doesn't hold `key`. O(n) in the spans.
    pub fn remove<B>(&self, timeline: &B, key: &K) -> Option<Change<K, T>>
    where
        B: Timeline<Key = K, Track = T> + ?Sized,
    {
        let span = timeline.span(timeline.index_of(key)?);
        Some(Change {
            key: key.clone(),
            action: Action::Delete,
            span,
            reason: Reason::Imperative,
        })
    }

    fn interrupt<B>(&mut self, timeline: &B) -> Option<Message<K, T>>
    where
        B: Timeline<Key = K, Track = T> + ?Sized,
    {
        let cancelled = self.drags.cancel_active()?;
        put_back(cancelled.data, cancelled.was_active, timeline)
    }

    fn click<B>(&self, timeline: &B, grip: Grip<K, T>) -> Option<Ending<K, T>>
    where
        B: Timeline<Key = K, Track = T> + ?Sized,
    {
        let Gesture::Draw { start } = grip.gesture else {
            return None;
        };
        let options = self.options;
        let size = options.size?;
        let span = Span::new(grip.from.track, start, start + size);
        let span = options.fit(span, Keep::Size);
        options.allowed(timeline, &grip.key, &span).then(|| {
            Ending::Change(Change {
                key: grip.key,
                action: Action::Draw,
                span,
                reason: Reason::Drag,
            })
        })
    }
}

fn put_back<B>(
    grip: Grip<B::Key, B::Track>,
    started: bool,
    timeline: &B,
) -> Option<Message<B::Key, B::Track>>
where
    B: Timeline + ?Sized,
{
    let held = timeline.index_of(&grip.key).is_some();
    let moved = !matches!(grip.gesture, Gesture::Draw { .. });
    (started && moved && held).then(|| Message {
        kind: Heard::Cancel,
        key: grip.key,
        span: grip.from,
    })
}

fn box_of<T: PartialEq>(tracks: &[(T, Rect)], track: &T) -> Option<Rect> {
    tracks
        .iter()
        .find(|(t, _)| t == track)
        .map(|&(_, rect)| rect)
}

impl Options {
    fn shortest(self) -> f64 {
        js_max(self.min_size.unwrap_or(self.step), self.step)
    }

    fn snap(self, n: f64, round: fn(f64) -> f64) -> f64 {
        on_grid(n, self.min, self.step, round)
    }

    fn fit<T>(self, span: Span<T>, keep: Keep) -> Span<T> {
        let Span {
            track,
            mut start,
            mut end,
        } = span;
        let (lo, hi) = (self.min, self.max);
        let longest = self.max_size.unwrap_or(hi - lo);
        match keep {
            Keep::Size => {
                let size = end - start;
                start = js_min(js_max(start, lo), hi - size);
                end = start + size;
            }
            Keep::Start => {
                end = js_min(
                    js_min(hi, start + longest),
                    js_max(end, start + self.shortest()),
                );
            }
            Keep::End => {
                start = js_max(
                    js_max(lo, end - longest),
                    js_min(start, end - self.shortest()),
                );
            }
        }
        Span { track, start, end }
    }

    fn unsnapped_value_at(self, rect: Option<Rect>, at: Point, dir: LayoutDirection) -> f64 {
        let (min, max) = (self.min, self.max);
        let Some(rect) = rect else {
            return min;
        };
        let truthy = |v: f64| v != 0.0 && !v.is_nan();
        let mut fraction = match self.axis {
            Axis::Y if truthy(rect.h) => (at.y - rect.y) / rect.h,
            Axis::X if truthy(rect.w) => (at.x - rect.x) / rect.w,
            _ => 0.0,
        };
        if self.axis == Axis::X && dir == LayoutDirection::RightToLeft {
            fraction = 1.0 - fraction;
        }
        min + js_min(1.0, js_max(0.0, fraction)) * (max - min)
    }

    fn track_at<T: Clone>(self, tracks: &[(T, Rect)], at: Point) -> Option<T> {
        let mut best: Option<(&T, f64)> = None;
        for (track, rect) in tracks {
            let (along, from, to) = match self.axis {
                Axis::Y => (at.x, rect.x, rect.right()),
                Axis::X => (at.y, rect.y, rect.bottom()),
            };
            let distance = if along < from {
                from - along
            } else if along > to {
                along - to
            } else {
                0.0
            };
            if best.is_none_or(|(_, nearest)| distance < nearest) {
                best = Some((track, distance));
            }
        }
        best.map(|(track, _)| track.clone())
    }

    fn allowed<B: Timeline + ?Sized>(
        self,
        timeline: &B,
        key: &B::Key,
        span: &Span<B::Track>,
    ) -> bool {
        self.overlap
            || (0..timeline.len()).all(|i| frees(&timeline.key(i), &timeline.span(i), key, span))
    }

    fn alive<B: Timeline + ?Sized>(self, grip: &Grip<B::Key, B::Track>, timeline: &B) -> bool {
        if grip.ended_by_app {
            return false;
        }
        let drawn = matches!(grip.gesture, Gesture::Draw { .. });
        if !drawn && timeline.index_of(&grip.key).is_none() {
            return false;
        }
        (grip.last_shown.as_ref()).is_none_or(|shown| self.allowed(timeline, &grip.key, shown))
    }

    fn next<K, T: Clone + PartialEq>(
        self,
        grip: &Grip<K, T>,
        at: Point,
        tracks: &[(T, Rect)],
        dir: LayoutDirection,
    ) -> Span<T> {
        let from = &grip.from;
        match grip.gesture {
            Gesture::Draw { start } => {
                let track = &from.track;
                let v = self.unsnapped_value_at(box_of(tracks, track), at, dir);
                match v >= start {
                    true => {
                        let end = self.snap(v, f64::ceil);
                        self.fit(Span::new(track.clone(), start, end), Keep::Start)
                    }
                    false => {
                        let begin = self.snap(v, f64::floor);
                        let end = start + self.step;
                        self.fit(Span::new(track.clone(), begin, end), Keep::End)
                    }
                }
            }
            Gesture::Resize(edge) => {
                let v = self.unsnapped_value_at(box_of(tracks, &from.track), at, dir);
                let v = self.snap(v, js_round);
                match edge {
                    Edge::Start => self.fit(Span::new(from.track.clone(), v, from.end), Keep::End),
                    Edge::End => {
                        self.fit(Span::new(from.track.clone(), from.start, v), Keep::Start)
                    }
                }
            }
            Gesture::Move { grab } => {
                let track = self
                    .track_at(tracks, at)
                    .unwrap_or_else(|| from.track.clone());
                let v = self.unsnapped_value_at(box_of(tracks, &track), at, dir);
                let start = self.snap(v - grab, js_round);
                let end = start + from.end - from.start;
                self.fit(Span::new(track, start, end), Keep::Size)
            }
        }
    }
}

fn on_grid(value: f64, min: f64, step: f64, round: fn(f64) -> f64) -> f64 {
    if step.is_nan() || step <= 0.0 {
        return value;
    }
    let base = if min.is_finite() { min } else { 0.0 };
    let count = js_to_precision_15((value - base) / step);
    let decimals = decimals_of(step).max(decimals_of(base)).min(100);
    js_to_fixed(base + round(count) * step, decimals)
}

/// JavaScript's `Math.round`, which picks the nearer whole number, and of two as near the greater.
fn js_round(v: f64) -> f64 {
    let floor = v.floor();
    match v - floor == 0.5 {
        true if floor == -1.0 => -0.0,
        true => floor + 1.0,
        false => v.round(),
    }
}

/// JavaScript's `Math.min` of two, which is NaN when either is.
fn js_min(a: f64, b: f64) -> f64 {
    match (
        a.is_nan() || b.is_nan(),
        a < b || (a == b && a.is_sign_negative()),
    ) {
        (true, _) => f64::NAN,
        (false, true) => a,
        (false, false) => b,
    }
}

/// JavaScript's `Math.max` of two, which is NaN when either is.
fn js_max(a: f64, b: f64) -> f64 {
    match (
        a.is_nan() || b.is_nan(),
        a > b || (a == b && a.is_sign_positive()),
    ) {
        (true, _) => f64::NAN,
        (false, true) => a,
        (false, false) => b,
    }
}

/// JavaScript's `Number(v.toPrecision(15))`, which rounds `v` to 15 significant digits and a tie
/// away from zero.
fn js_to_precision_15(v: f64) -> f64 {
    if !v.is_finite() || v == 0.0 {
        return if v == 0.0 { 0.0 } else { v };
    }
    let near = format!("{:.15e}", v.abs());
    let (digits, exponent) = near.split_once('e').unwrap_or((&near, "0"));
    if digits.ends_with('5') {
        let exact = format!("{:.799e}", v.abs());
        let (mantissa, _) = exact.split_once('e').unwrap_or((&exact, "0"));
        let mantissa = mantissa.replace('.', "");
        let tie = mantissa.as_bytes()[15] == b'5' && mantissa[16..].bytes().all(|b| b == b'0');
        if tie {
            let up = add_one_in_last_place(&mantissa[..15]);
            let shift = exponent.parse::<i32>().unwrap_or(0) - 14 + (up.len() as i32 - 15);
            let magnitude = format!("{}e{shift}", &up[..15]).parse().unwrap_or(v.abs());
            return v.signum() * magnitude;
        }
    }
    format!("{v:.14e}").parse().unwrap_or(v)
}

/// JavaScript's `Number(v.toFixed(places))`, which rounds `v` to `places` decimals and a tie away
/// from zero, and leaves it from 1e21 up.
fn js_to_fixed(v: f64, places: usize) -> f64 {
    if !v.is_finite() || v.abs() >= 1e21 || v == 0.0 {
        return v + 0.0;
    }
    let near = format!("{:.*}", places + 1, v.abs());
    if near.ends_with('5') {
        let exact = format!("{:.1100}", v.abs());
        let point = exact.find('.').unwrap_or(exact.len());
        let cut = point + 1 + places;
        let (head, tail) = exact.split_at(cut.min(exact.len()));
        let tie = tail.starts_with('5') && tail[1..].bytes().all(|b| b == b'0');
        if tie {
            let digits: String = head.chars().filter(|c| *c != '.').collect();
            let up = add_one_in_last_place(&digits);
            let whole = up.len() - places;
            let text = format!("{}.{}", &up[..whole], &up[whole..]);
            let magnitude: f64 = text.parse().unwrap_or(v.abs());
            return if v < 0.0 { -magnitude } else { magnitude };
        }
    }
    format!("{v:.places$}").parse().unwrap_or(v)
}

fn add_one_in_last_place(digits: &str) -> String {
    let mut out: Vec<u8> = digits.bytes().collect();
    for b in out.iter_mut().rev() {
        if *b == b'9' {
            *b = b'0';
        } else {
            *b += 1;
            return String::from_utf8(out).unwrap_or_default();
        }
    }
    let mut carried = vec![b'1'];
    carried.extend(out);
    String::from_utf8(carried).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Mods;

    const LTR: LayoutDirection = LayoutDirection::LeftToRight;
    const RTL: LayoutDirection = LayoutDirection::RightToLeft;

    #[derive(Clone, Debug)]
    struct Booking {
        id: &'static str,
        track: &'static str,
        start: f64,
        end: f64,
        locked: bool,
    }

    impl Item for Booking {
        type Key = &'static str;
        fn key(&self) -> &'static str {
            self.id
        }
        fn label(&self) -> &str {
            self.id
        }
        fn disabled(&self) -> bool {
            self.locked
        }
    }

    impl Ranged for Booking {
        type Track = &'static str;
        fn span(&self) -> Span<&'static str> {
            Span::new(self.track, self.start, self.end)
        }
    }

    type Board = Spans<&'static str, &'static str>;

    fn at(h: f64, m: f64) -> f64 {
        h * 60.0 + m
    }

    fn booking(id: &'static str, track: &'static str, start: f64, end: f64) -> Booking {
        Booking {
            id,
            track,
            start,
            end,
            locked: false,
        }
    }

    fn rooms() -> (Board, Vec<Booking>) {
        let options = Options {
            min: at(9.0, 0.0),
            max: at(17.0, 0.0),
            step: 30.0,
            axis: Axis::X,
            overlap: false,
            ..Options::default()
        };
        let bookings = vec![
            booking("standup", "Atlas", at(9.0, 30.0), at(11.0, 0.0)),
            booking("review", "Birch", at(13.0, 0.0), at(15.0, 0.0)),
        ];
        (Spans::new(options), bookings)
    }

    fn room_boxes() -> Vec<(&'static str, Rect)> {
        vec![
            ("Atlas", Rect::new(0.0, 0.0, 480.0, 40.0)),
            ("Birch", Rect::new(0.0, 40.0, 480.0, 40.0)),
        ]
    }

    fn week() -> (Board, Vec<Booking>) {
        let options = Options {
            min: at(8.0, 0.0),
            max: at(14.0, 0.0),
            step: 30.0,
            min_size: Some(60.0),
            max_size: Some(180.0),
            size: Some(60.0),
            ..Options::default()
        };
        let bookings = vec![
            booking("gym", "Mon", at(9.0, 0.0), at(10.0, 0.0)),
            booking("call", "Mon", at(9.0, 30.0), at(11.0, 0.0)),
            booking("lunch", "Tue", at(12.0, 0.0), at(13.0, 0.0)),
        ];
        (Spans::new(options), bookings)
    }

    const DAYS: [&str; 3] = ["Mon", "Tue", "Wed"];

    fn day_boxes() -> Vec<(&'static str, Rect)> {
        vec![
            ("Mon", Rect::new(0.0, 0.0, 100.0, 360.0)),
            ("Tue", Rect::new(100.0, 0.0, 100.0, 360.0)),
            ("Wed", Rect::new(200.0, 0.0, 100.0, 360.0)),
        ]
    }

    fn press(key: KeyName<'static>) -> KeyPress<'static> {
        KeyPress {
            key,
            mods: Mods::NONE,
            repeat: false,
            now: 0.0,
        }
    }

    fn with(key: KeyName<'static>, mods: Mods) -> KeyPress<'static> {
        KeyPress { mods, ..press(key) }
    }

    fn shift(key: KeyName<'static>) -> KeyPress<'static> {
        let mods = Mods {
            shift: true,
            ..Mods::NONE
        };
        with(key, mods)
    }

    fn change(
        key: &'static str,
        action: Action,
        span: Span<&'static str>,
        reason: Reason,
    ) -> Change<&'static str, &'static str> {
        Change {
            key,
            action,
            span,
            reason,
        }
    }

    fn moved_to(change: Option<Change<&'static str, &'static str>>) -> Option<Span<&'static str>> {
        change.map(|c| c.span)
    }

    fn take(bookings: &mut Vec<Booking>, change: &Change<&'static str, &'static str>) {
        let Change { key, span, .. } = change;
        match change.action {
            Action::Draw => bookings.push(booking(key, span.track, span.start, span.end)),
            Action::Delete => bookings.retain(|b| b.id != *key),
            Action::Move | Action::Resize => {
                let b = bookings.iter_mut().find(|b| b.id == *key).unwrap();
                (b.track, b.start, b.end) = (span.track, span.start, span.end);
            }
        }
    }

    fn drag_span(
        board: &mut Board,
        bookings: &[Booking],
        boxes: &[(&'static str, Rect)],
        on: &'static str,
        edge: Option<Edge>,
        from: Point,
        to: &[Point],
    ) -> Option<Ending<&'static str, &'static str>> {
        let id = board
            .press_span(bookings, &on, edge, boxes, from, LTR)
            .id
            .unwrap();
        for &point in to {
            board.drag_to(bookings, id, point, boxes, LTR);
        }
        board.end(bookings, id, DragEnd::Commit)
    }

    fn committed(
        ending: Option<Ending<&'static str, &'static str>>,
    ) -> Change<&'static str, &'static str> {
        match ending {
            Some(Ending::Change(change)) => change,
            other => panic!("expected a change, got {other:?}"),
        }
    }

    #[test]
    fn standup_moves_by_half_hours_with_an_eighth_of_the_room() {
        let (mut board, bookings) = rooms();
        let held = Point::new(30.0 + 0.3 * 90.0, 20.0);
        let steps: Vec<Point> = (1..=10)
            .map(|i| Point::new(held.x + 6.0 * f64::from(i), held.y))
            .collect();
        let ending = drag_span(
            &mut board,
            &bookings,
            &room_boxes(),
            "standup",
            None,
            held,
            &steps,
        );
        let span = Span::new("Atlas", at(10.0, 30.0), at(12.0, 0.0));
        assert_eq!(
            committed(ending),
            change("standup", Action::Move, span, Reason::Drag)
        );
    }

    #[test]
    fn a_drag_on_an_empty_room_books_from_the_half_hour_it_falls_in() {
        let (mut board, bookings) = rooms();
        let boxes = room_boxes();
        let from = Point::new(0.05 * 480.0, 60.0);
        let mut proposed = None;
        let pressed = board.press_track(&bookings, &"Birch", &boxes, from, LTR, |span| {
            proposed = Some(span.clone());
            Some("booking-1")
        });
        assert_eq!(
            proposed,
            Some(Span::new("Birch", at(9.0, 0.0), at(9.0, 30.0)))
        );
        let id = pressed.id.unwrap();
        assert_eq!(board.pressed(), Some(&Target::Track("Birch")));
        assert_eq!(board.draft(&bookings[..]), None);
        board.drag_to(&bookings, id, Point::new(from.x + 60.0, 60.0), &boxes, LTR);
        let drawn = Span::new("Birch", at(9.0, 0.0), at(10.0, 30.0));
        let draft = Draft {
            key: "booking-1",
            action: Action::Draw,
            span: Some(drawn.clone()),
        };
        assert_eq!(board.draft(&bookings[..]), Some(draft));
        let shown = board.shown(&bookings[..]);
        assert_eq!(shown.last(), Some(&("booking-1", drawn.clone())));
        assert_eq!(shown.len(), 3);
        let made = committed(board.end(&bookings, id, DragEnd::Commit));
        assert_eq!(made, change("booking-1", Action::Draw, drawn, Reason::Drag));
        assert_eq!(made.message().kind, Heard::Draw);
        assert_eq!(board.drag_id(), None);
    }

    #[test]
    fn a_draw_toward_the_start_keeps_the_pressed_step_as_its_end() {
        let (mut board, bookings) = rooms();
        let boxes = room_boxes();
        let from = Point::new(200.0, 60.0);
        let id = board
            .press_track(&bookings, &"Birch", &boxes, from, LTR, |_| Some("new"))
            .id
            .unwrap();
        board.drag_to(&bookings, id, Point::new(95.0, 60.0), &boxes, LTR);
        let made = committed(board.end(&bookings, id, DragEnd::Commit));
        assert_eq!(
            made.span,
            Span::new("Birch", at(10.0, 30.0), at(12.0, 30.0))
        );
    }

    #[test]
    fn a_drawn_span_stays_on_its_track_and_stops_at_a_booking() {
        let (mut board, bookings) = rooms();
        let boxes = room_boxes();
        let id = board
            .press_track(
                &bookings,
                &"Birch",
                &boxes,
                Point::new(130.0, 60.0),
                LTR,
                |_| Some("new"),
            )
            .id
            .unwrap();
        board.drag_to(&bookings, id, Point::new(200.0, 20.0), &boxes, LTR);
        let far = Point::new(300.0, 20.0);
        board.drag_to(&bookings, id, far, &boxes, LTR);
        let made = committed(board.end(&bookings, id, DragEnd::Commit));
        assert_eq!(made.span, Span::new("Birch", at(11.0, 0.0), at(12.0, 30.0)));
    }

    #[test]
    fn a_click_on_an_empty_day_books_an_hour_and_without_size_nothing() {
        let (mut board, bookings) = week();
        let boxes = day_boxes();
        let wed = Point::new(250.0, 15.0);
        let id = board
            .press_track(&bookings, &"Wed", &boxes, wed, LTR, |_| Some("new"))
            .id
            .unwrap();
        board.drag_to(&bookings, id, Point::new(251.0, 16.0), &boxes, LTR);
        let made = committed(board.end(&bookings, id, DragEnd::Commit));
        let hour = Span::new("Wed", at(8.0, 0.0), at(9.0, 0.0));
        assert_eq!(made, change("new", Action::Draw, hour, Reason::Drag));

        let (mut board, bookings) = rooms();
        let id = board
            .press_track(&bookings, &"Birch", &room_boxes(), wed, LTR, |_| {
                Some("new")
            })
            .id
            .unwrap();
        assert_eq!(board.end(&bookings, id, DragEnd::Commit), None);
    }

    #[test]
    fn a_click_that_would_overlap_with_overlap_off_books_nothing() {
        let (mut board, bookings) = rooms();
        board.set_options(Options {
            size: Some(120.0),
            ..board.options()
        });
        let boxes = room_boxes();
        let id = board
            .press_track(
                &bookings,
                &"Atlas",
                &boxes,
                Point::new(5.0, 20.0),
                LTR,
                |_| Some("new"),
            )
            .id
            .unwrap();
        assert_eq!(board.end(&bookings, id, DragEnd::Commit), None);
        let id = board
            .press_track(
                &bookings,
                &"Atlas",
                &boxes,
                Point::new(125.0, 20.0),
                LTR,
                |_| Some("new"),
            )
            .id
            .unwrap();
        let made = committed(board.end(&bookings, id, DragEnd::Commit));
        assert_eq!(made.span, Span::new("Atlas", at(11.0, 0.0), at(13.0, 0.0)));
    }

    #[test]
    fn create_refusing_a_span_draws_nothing() {
        let (mut board, bookings) = rooms();
        let pressed = board.press_track(
            &bookings,
            &"Birch",
            &room_boxes(),
            Point::new(5.0, 60.0),
            LTR,
            |_| None,
        );
        assert_eq!(
            pressed,
            Pressed {
                id: None,
                interrupted: None
            }
        );
        assert_eq!(board.drag_id(), None);
    }

    #[test]
    fn gym_moves_down_an_hour_and_call_resizes_up_to_three_hours() {
        let (mut board, bookings) = week();
        let boxes = day_boxes();
        let gym = Point::new(50.0, 90.0);
        let ending = drag_span(
            &mut board,
            &bookings,
            &boxes,
            "gym",
            None,
            gym,
            &[Point::new(50.0, 150.0)],
        );
        let hour = Span::new("Mon", at(10.0, 0.0), at(11.0, 0.0));
        assert_eq!(
            committed(ending),
            change("gym", Action::Move, hour, Reason::Drag)
        );

        let end = Point::new(50.0, 180.0);
        let to = [Point::new(50.0, 300.0)];
        let ending = drag_span(
            &mut board,
            &bookings,
            &boxes,
            "call",
            Some(Edge::End),
            end,
            &to,
        );
        let longest = Span::new("Mon", at(9.0, 30.0), at(12.0, 30.0));
        assert_eq!(
            committed(ending),
            change("call", Action::Resize, longest, Reason::Drag)
        );
    }

    #[test]
    fn an_edge_stops_at_min_size_and_at_the_track_ends() {
        let (mut board, bookings) = week();
        let boxes = day_boxes();
        let start = Point::new(50.0, 90.0);
        let to = [Point::new(50.0, 340.0)];
        let ending = drag_span(
            &mut board,
            &bookings,
            &boxes,
            "call",
            Some(Edge::Start),
            start,
            &to,
        );
        assert_eq!(
            committed(ending).span,
            Span::new("Mon", at(10.0, 0.0), at(11.0, 0.0))
        );

        let to = [Point::new(50.0, -40.0)];
        let ending = drag_span(
            &mut board,
            &bookings,
            &boxes,
            "call",
            Some(Edge::Start),
            start,
            &to,
        );
        assert_eq!(
            committed(ending).span,
            Span::new("Mon", at(8.0, 0.0), at(11.0, 0.0))
        );

        let gym = Point::new(50.0, 90.0);
        let to = [Point::new(50.0, 900.0)];
        let ending = drag_span(&mut board, &bookings, &boxes, "gym", None, gym, &to);
        assert_eq!(
            committed(ending).span,
            Span::new("Mon", at(13.0, 0.0), at(14.0, 0.0))
        );
    }

    #[test]
    fn a_moved_span_goes_to_the_track_under_the_pointer_or_the_nearest() {
        let (mut board, bookings) = rooms();
        let boxes = room_boxes();
        let held = Point::new(57.0, 20.0);
        let ending = drag_span(
            &mut board,
            &bookings,
            &boxes,
            "standup",
            None,
            held,
            &[Point::new(57.0, 60.0)],
        );
        let birch = Span::new("Birch", at(9.0, 30.0), at(11.0, 0.0));
        assert_eq!(committed(ending).span, birch);

        let ending = drag_span(
            &mut board,
            &bookings,
            &boxes,
            "standup",
            None,
            held,
            &[Point::new(57.0, 500.0)],
        );
        assert_eq!(committed(ending).span.track, "Birch");
        let ending = drag_span(
            &mut board,
            &bookings,
            &boxes,
            "standup",
            None,
            held,
            &[Point::new(57.0, -500.0)],
        );
        assert_eq!(committed(ending).span.track, "Atlas");
    }

    #[test]
    fn with_overlap_off_a_drag_stops_where_the_last_move_fit() {
        let (mut board, mut bookings) = rooms();
        bookings.push(booking("board", "Atlas", at(14.0, 0.0), at(16.0, 0.0)));
        let boxes = room_boxes();
        let held = Point::new(57.0, 20.0);
        let to = [Point::new(177.0, 20.0), Point::new(267.0, 20.0)];
        let ending = drag_span(&mut board, &bookings, &boxes, "standup", None, held, &to);
        let fit = Span::new("Atlas", at(11.0, 30.0), at(13.0, 0.0));
        assert_eq!(committed(ending).span, fit);

        let id = board
            .press_span(&bookings, &"standup", None, &boxes, held, LTR)
            .id
            .unwrap();
        board.drag_to(&bookings, id, Point::new(267.0, 20.0), &boxes, LTR);
        let draft = Draft {
            key: "standup",
            action: Action::Move,
            span: None,
        };
        assert_eq!(board.draft(&bookings[..]), Some(draft));
        assert_eq!(board.end(&bookings, id, DragEnd::Commit), None);
    }

    #[test]
    fn a_release_where_the_drag_began_still_commits() {
        let (mut board, bookings) = rooms();
        let held = Point::new(57.0, 20.0);
        let to = [Point::new(70.0, 20.0), Point::new(57.0, 20.0)];
        let ending = drag_span(
            &mut board,
            &bookings,
            &room_boxes(),
            "standup",
            None,
            held,
            &to,
        );
        assert_eq!(committed(ending).span, bookings[0].span());
    }

    #[test]
    fn a_press_released_before_the_threshold_on_a_span_commits_nothing() {
        let (mut board, bookings) = rooms();
        let held = Point::new(57.0, 20.0);
        let to = [Point::new(58.0, 21.0)];
        let ending = drag_span(
            &mut board,
            &bookings,
            &room_boxes(),
            "standup",
            None,
            held,
            &to,
        );
        assert_eq!(ending, None);
    }

    #[test]
    fn a_cancel_puts_back_and_says_so_only_for_a_move_or_resize_that_started() {
        let (mut board, bookings) = rooms();
        let boxes = room_boxes();
        let held = Point::new(57.0, 20.0);
        let id = board
            .press_span(&bookings, &"standup", None, &boxes, held, LTR)
            .id
            .unwrap();
        board.drag_to(&bookings, id, Point::new(117.0, 20.0), &boxes, LTR);
        let back = Message {
            kind: Heard::Cancel,
            key: "standup",
            span: bookings[0].span(),
        };
        assert_eq!(
            board.end(&bookings, id, DragEnd::Cancel),
            Some(Ending::PutBack(back))
        );
        assert_eq!(board.draft(&bookings[..]), None);

        let id = board
            .press_span(&bookings, &"standup", None, &boxes, held, LTR)
            .id
            .unwrap();
        assert_eq!(board.end(&bookings, id, DragEnd::Cancel), None);

        let id = board
            .press_track(
                &bookings,
                &"Birch",
                &boxes,
                Point::new(5.0, 60.0),
                LTR,
                |_| Some("new"),
            )
            .id
            .unwrap();
        board.drag_to(&bookings, id, Point::new(100.0, 60.0), &boxes, LTR);
        assert_eq!(board.end(&bookings, id, DragEnd::Cancel), None);
    }

    #[test]
    fn cancel_from_code_puts_the_drag_back() {
        let (mut board, bookings) = rooms();
        let boxes = room_boxes();
        let held = Point::new(57.0, 20.0);
        let id = board
            .press_span(&bookings, &"standup", Some(Edge::End), &boxes, held, LTR)
            .id
            .unwrap();
        board.drag_to(&bookings, id, Point::new(117.0, 20.0), &boxes, LTR);
        assert_eq!(board.cancel(&bookings).map(|m| m.kind), Some(Heard::Cancel));
        assert_eq!(board.end(&bookings, id, DragEnd::Commit), None);
        assert_eq!(board.cancel(&bookings), None);
    }

    #[test]
    fn a_press_while_a_drag_is_open_cancels_that_drag_first() {
        let (mut board, mut bookings) = rooms();
        bookings[1].locked = true;
        let boxes = room_boxes();
        let held = Point::new(57.0, 20.0);
        let first = board
            .press_span(&bookings, &"standup", None, &boxes, held, LTR)
            .id
            .unwrap();
        board.drag_to(&bookings, first, Point::new(117.0, 20.0), &boxes, LTR);
        let second = board.press_span(
            &bookings,
            &"review",
            None,
            &boxes,
            Point::new(300.0, 60.0),
            LTR,
        );
        assert_eq!(second.id, None);
        assert_eq!(second.interrupted.map(|m| m.span), Some(bookings[0].span()));
        assert_eq!(board.end(&bookings, first, DragEnd::Commit), None);

        let first = board
            .press_span(&bookings, &"standup", None, &boxes, held, LTR)
            .id
            .unwrap();
        let ghost = board.press_span(&bookings, &"gone", None, &boxes, held, LTR);
        assert_eq!(
            ghost,
            Pressed {
                id: None,
                interrupted: None
            }
        );
        assert_eq!(board.drag_id(), Some(first));
        let drawn = board.press_track(
            &bookings,
            &"Birch",
            &boxes,
            Point::new(5.0, 60.0),
            LTR,
            |_| None,
        );
        assert_eq!(
            drawn,
            Pressed {
                id: None,
                interrupted: None
            }
        );
        assert_eq!(board.drag_id(), None);
    }

    #[test]
    fn a_press_at_a_point_that_isnt_finite_starts_nothing() {
        let (mut board, bookings) = rooms();
        let nowhere = Point::new(f64::NAN, 20.0);
        let pressed = board.press_span(&bookings, &"standup", None, &room_boxes(), nowhere, LTR);
        assert_eq!(pressed.id, None);
        let pressed = board.press_track(&bookings, &"Atlas", &room_boxes(), nowhere, LTR, |_| {
            Some("x")
        });
        assert_eq!(pressed.id, None);
    }

    #[test]
    fn the_draft_rebases_on_the_spans_the_app_holds_and_ends_when_they_clash() {
        let (mut board, mut bookings) = rooms();
        let boxes = room_boxes();
        let held = Point::new(57.0, 20.0);
        let id = board
            .press_span(&bookings, &"standup", None, &boxes, held, LTR)
            .id
            .unwrap();
        board.drag_to(&bookings, id, Point::new(117.0, 20.0), &boxes, LTR);
        bookings[1].start = at(14.0, 0.0);
        let shown = board.shown(&bookings[..]);
        assert_eq!(
            shown[0].1,
            Span::new("Atlas", at(10.0, 30.0), at(12.0, 0.0))
        );
        assert_eq!(shown[1].1, bookings[1].span());

        bookings.push(booking("lunch", "Atlas", at(11.0, 30.0), at(12.0, 0.0)));
        assert_eq!(board.draft(&bookings[..]), None);
        board.drag_to(&bookings, id, Point::new(118.0, 20.0), &boxes, LTR);
        bookings.pop();
        board.drag_to(&bookings, id, Point::new(119.0, 20.0), &boxes, LTR);
        assert_eq!(board.draft(&bookings[..]), None);
        assert_eq!(board.end(&bookings, id, DragEnd::Commit), None);

        let id = board
            .press_span(&bookings, &"standup", None, &boxes, held, LTR)
            .id
            .unwrap();
        board.drag_to(&bookings, id, Point::new(117.0, 20.0), &boxes, LTR);
        let standup = bookings.remove(0);
        assert_eq!(board.draft(&bookings[..]), None);
        board.drag_to(&bookings, id, Point::new(118.0, 20.0), &boxes, LTR);
        bookings.insert(0, standup);
        assert_eq!(board.end(&bookings, id, DragEnd::Commit), None);
    }

    #[test]
    fn arrows_along_move_by_a_step_and_shift_moves_the_end() {
        let (board, bookings) = rooms();
        let span = |start: f64, end: f64| Some(Span::new("Atlas", start, end));
        let key = |p: KeyPress<'static>, dir| {
            board.on_key(&bookings, &"standup", &p, dir, &["Atlas", "Birch"])
        };
        let right = key(press(KeyName::Right), LTR);
        assert!(right.handled);
        assert_eq!(right.focus, None);
        let later = change(
            "standup",
            Action::Move,
            span(600.0, 690.0).unwrap(),
            Reason::MoveKey,
        );
        assert_eq!(right.change, Some(later));
        assert_eq!(
            moved_to(key(press(KeyName::Left), LTR).change),
            span(540.0, 630.0)
        );
        assert_eq!(
            moved_to(key(press(KeyName::Right), RTL).change),
            span(540.0, 630.0)
        );
        assert_eq!(
            moved_to(key(press(KeyName::Left), RTL).change),
            span(600.0, 690.0)
        );
        let longer = key(shift(KeyName::Right), LTR).change.unwrap();
        assert_eq!(
            (longer.action, longer.span),
            (Action::Resize, span(570.0, 690.0).unwrap())
        );
        assert_eq!(
            moved_to(key(shift(KeyName::Left), LTR).change),
            span(570.0, 630.0)
        );
    }

    #[test]
    fn arrows_across_go_through_the_tracks_order_and_keep_focus() {
        let (board, bookings) = week();
        let gym = |p: KeyPress<'static>, dir| board.on_key(&bookings, &"gym", &p, dir, &DAYS);
        let right = gym(press(KeyName::Right), LTR);
        let tue = Span::new("Tue", at(9.0, 0.0), at(10.0, 0.0));
        assert_eq!(
            right.change,
            Some(change("gym", Action::Move, tue.clone(), Reason::MoveKey))
        );
        assert_eq!(right.focus, Some("gym"));
        assert_eq!(moved_to(gym(press(KeyName::Left), RTL).change), Some(tue));
        assert_eq!(gym(press(KeyName::Left), LTR), Outcome::default());
        assert_eq!(gym(shift(KeyName::Right), LTR), Outcome::default());
        let down = gym(press(KeyName::Down), LTR).change.unwrap();
        assert_eq!(down.span, Span::new("Mon", at(9.0, 30.0), at(10.0, 30.0)));

        let reversed = ["Wed", "Tue", "Mon"];
        let back = board.on_key(&bookings, &"gym", &press(KeyName::Left), LTR, &reversed);
        assert_eq!(back.change.map(|c| c.span.track), Some("Tue"));
        let unlisted = ["Tue", "Wed"];
        let first = board.on_key(&bookings, &"gym", &press(KeyName::Right), LTR, &unlisted);
        assert_eq!(first.change.map(|c| c.span.track), Some("Tue"));
        let before = board.on_key(&bookings, &"gym", &press(KeyName::Left), LTR, &unlisted);
        assert_eq!(before, Outcome::default());
    }

    #[test]
    fn on_the_x_axis_up_and_down_go_across_and_right_to_left_keeps_them() {
        let (board, bookings) = rooms();
        let rooms = ["Atlas", "Birch"];
        for dir in [LTR, RTL] {
            let down = board.on_key(&bookings, &"standup", &press(KeyName::Down), dir, &rooms);
            assert_eq!(down.change.map(|c| c.span.track), Some("Birch"));
            assert_eq!(down.focus, Some("standup"));
            let up = board.on_key(&bookings, &"standup", &press(KeyName::Up), dir, &rooms);
            assert_eq!(up, Outcome::default());
        }
    }

    #[test]
    fn delete_and_backspace_delete_and_stop_the_key_only_when_the_app_takes_it() {
        let (board, bookings) = rooms();
        for name in [KeyName::Delete, KeyName::Backspace] {
            let outcome = board.on_key(&bookings, &"standup", &press(name), LTR, &[]);
            let gone = change(
                "standup",
                Action::Delete,
                bookings[0].span(),
                Reason::RemovePress,
            );
            assert_eq!(outcome.change, Some(gone.clone()));
            assert!(outcome.stops(true));
            assert!(!outcome.stops(false));
            assert_eq!(gone.message().kind, Heard::Delete);
        }
        let right = board.on_key(&bookings, &"standup", &press(KeyName::Right), LTR, &[]);
        assert!(right.stops(false));
    }

    #[test]
    fn a_key_with_alt_command_or_control_or_on_a_disabled_span_isnt_the_spans() {
        let (board, mut bookings) = rooms();
        let held = [
            Mods {
                alt: true,
                ..Mods::NONE
            },
            Mods {
                primary: true,
                ..Mods::NONE
            },
            Mods {
                secondary: true,
                ..Mods::NONE
            },
        ];
        for mods in held {
            for name in [KeyName::Right, KeyName::Down, KeyName::Delete] {
                let outcome = board.on_key(
                    &bookings,
                    &"standup",
                    &with(name, mods),
                    LTR,
                    &["Atlas", "Birch"],
                );
                assert_eq!(outcome, Outcome::default());
            }
        }
        bookings[0].locked = true;
        for name in [
            KeyName::Right,
            KeyName::Down,
            KeyName::Delete,
            KeyName::Backspace,
        ] {
            let outcome = board.on_key(
                &bookings,
                &"standup",
                &press(name),
                LTR,
                &["Atlas", "Birch"],
            );
            assert_eq!(outcome, Outcome::default());
        }
        let missing = board.on_key(&bookings, &"gone", &press(KeyName::Right), LTR, &[]);
        assert_eq!(missing, Outcome::default());
        let other = board.on_key(&bookings, &"review", &press(KeyName::Enter), LTR, &[]);
        assert_eq!(other, Outcome::default());
    }

    #[test]
    fn a_key_while_a_pointer_drags_isnt_the_spans_but_while_pending_it_is() {
        let (mut board, bookings) = rooms();
        let boxes = room_boxes();
        let id = board
            .press_span(
                &bookings,
                &"review",
                None,
                &boxes,
                Point::new(300.0, 60.0),
                LTR,
            )
            .id
            .unwrap();
        let right = board.on_key(&bookings, &"standup", &press(KeyName::Right), LTR, &[]);
        assert!(right.handled);
        board.drag_to(&bookings, id, Point::new(330.0, 60.0), &boxes, LTR);
        let right = board.on_key(&bookings, &"standup", &press(KeyName::Right), LTR, &[]);
        assert_eq!(right, Outcome::default());
    }

    #[test]
    fn a_key_that_leaves_the_span_or_would_overlap_changes_nothing_but_is_handled() {
        let (board, mut bookings) = rooms();
        bookings[0].start = at(9.0, 0.0);
        bookings.push(booking("board", "Atlas", at(11.0, 0.0), at(12.0, 0.0)));
        let left = board.on_key(&bookings, &"standup", &press(KeyName::Left), LTR, &[]);
        assert_eq!((left.handled, left.change), (true, None));
        let right = board.on_key(&bookings, &"standup", &press(KeyName::Right), LTR, &[]);
        assert_eq!((right.handled, right.change), (true, None));
        let down = board.on_key(
            &bookings,
            &"standup",
            &press(KeyName::Down),
            LTR,
            &["Atlas", "Birch"],
        );
        assert_eq!(
            down.change.map(|c| c.span),
            Some(Span::new("Birch", 540.0, 660.0))
        );
    }

    #[test]
    fn update_and_remove_change_a_span_from_code() {
        let (board, mut bookings) = rooms();
        bookings[1].track = "Atlas";
        bookings[1].start = at(14.0, 0.0);
        bookings[1].end = at(16.0, 0.0);
        bookings[1].locked = true;
        let standup = bookings[0].span();
        let later = Patch {
            start: Some(standup.start + 30.0),
            end: Some(standup.end + 30.0),
            ..Patch::default()
        };
        let made = board.update(&bookings, &"standup", later).unwrap();
        let span = Span::new("Atlas", at(10.0, 0.0), at(11.0, 30.0));
        assert_eq!(
            made,
            change("standup", Action::Move, span, Reason::Imperative)
        );
        take(&mut bookings, &made);
        let longer = Patch {
            end: Some(at(11.0, 30.0) + 30.0),
            ..Patch::default()
        };
        let made = board.update(&bookings, &"standup", longer).unwrap();
        assert_eq!(made.span, Span::new("Atlas", at(10.0, 0.0), at(12.0, 0.0)));
        let earlier = Patch {
            start: Some(at(8.0, 0.0)),
            ..Patch::default()
        };
        let made = board.update(&bookings, &"standup", earlier).unwrap();
        assert_eq!(made.span, Span::new("Atlas", at(9.0, 0.0), at(11.0, 30.0)));
        let clash = Patch {
            end: Some(at(15.0, 0.0)),
            ..Patch::default()
        };
        assert_eq!(board.update(&bookings, &"standup", clash), None);
        let moved = Patch {
            track: Some("Birch"),
            ..Patch::default()
        };
        assert_eq!(
            board
                .update(&bookings, &"standup", moved)
                .unwrap()
                .span
                .track,
            "Birch"
        );
        let locked = board
            .update(&bookings, &"review", Patch::default())
            .unwrap();
        assert_eq!(locked.span, bookings[1].span());
        assert_eq!(board.update(&bookings, &"gone", Patch::default()), None);

        let gone = board.remove(&bookings, &"review").unwrap();
        assert_eq!(
            gone,
            change(
                "review",
                Action::Delete,
                bookings[1].span(),
                Reason::Imperative
            )
        );
        assert_eq!(board.remove(&bookings, &"gone"), None);
    }

    #[test]
    fn stack_spans_shares_a_day_between_spans_that_overlap() {
        let (_, bookings) = week();
        let lanes = stack_spans(&spans_of(&bookings[..]));
        assert_eq!(lanes["gym"], Lane { lane: 0, lanes: 2 });
        assert_eq!(lanes["call"], Lane { lane: 1, lanes: 2 });
        assert_eq!(lanes["lunch"], Lane { lane: 0, lanes: 1 });

        let day = |spans: &[(&'static str, f64, f64)]| {
            let spans: Vec<_> = spans
                .iter()
                .map(|&(k, s, e)| (k, Span::new("Mon", s, e)))
                .collect();
            stack_spans(&spans)
        };
        let touching = day(&[("a", 0.0, 10.0), ("b", 10.0, 20.0)]);
        assert_eq!(touching["a"], Lane { lane: 0, lanes: 1 });
        assert_eq!(touching["b"], Lane { lane: 0, lanes: 1 });

        let chain = day(&[
            ("e", 30.0, 40.0),
            ("c", 12.0, 20.0),
            ("a", 0.0, 10.0),
            ("b", 5.0, 15.0),
            ("d", 16.0, 30.0),
        ]);
        assert_eq!(chain["a"], Lane { lane: 0, lanes: 2 });
        assert_eq!(chain["b"], Lane { lane: 1, lanes: 2 });
        assert_eq!(chain["c"], Lane { lane: 0, lanes: 2 });
        assert_eq!(chain["d"], Lane { lane: 1, lanes: 2 });
        assert_eq!(chain["e"], Lane { lane: 0, lanes: 1 });

        let together = day(&[
            ("short", 0.0, 10.0),
            ("long", 0.0, 30.0),
            ("late", 20.0, 25.0),
        ]);
        assert_eq!(together["long"], Lane { lane: 0, lanes: 2 });
        assert_eq!(together["short"], Lane { lane: 1, lanes: 2 });
        assert_eq!(together["late"], Lane { lane: 1, lanes: 2 });
    }

    #[test]
    fn is_span_free_skips_its_own_key_other_tracks_and_touching_spans() {
        let (_, bookings) = week();
        let spans = spans_of(&bookings[..]);
        let noon = Span::new("Mon", at(12.0, 0.0), at(13.0, 0.0));
        assert!(is_span_free(&spans, &"new", &noon));
        let ten = Span::new("Mon", at(10.0, 0.0), at(11.0, 0.0));
        assert!(!is_span_free(&spans, &"new", &ten));
        assert!(is_span_free(&spans, &"call", &ten));
        let half = Span::new("Mon", at(9.0, 30.0), at(10.0, 30.0));
        assert!(!is_span_free(&spans, &"call", &half));
        let touching = Span::new("Mon", at(11.0, 0.0), at(12.0, 0.0));
        assert!(is_span_free(&spans, &"new", &touching));
        let tue = Span::new("Tue", at(10.0, 0.0), at(11.0, 0.0));
        assert!(is_span_free(&spans, &"new", &tue));
        let own = Span::new("Tue", at(12.0, 30.0), at(13.0, 30.0));
        assert!(is_span_free(&spans, &"lunch", &own));
        assert!(!is_span_free(&spans, &"gym", &own));
    }

    #[test]
    fn value_at_reads_the_snapped_value_under_a_point() {
        let (board, _) = week();
        let tue = day_boxes()[1].1;
        assert_eq!(
            board.value_at(tue, Point::new(112.0, 31.0), LTR),
            at(8.0, 30.0)
        );
        assert_eq!(
            board.value_at(tue, Point::new(112.0, 44.0), LTR),
            at(8.0, 30.0)
        );
        assert_eq!(
            board.value_at(tue, Point::new(112.0, 45.0), LTR),
            at(9.0, 0.0)
        );
        assert_eq!(
            board.value_at(tue, Point::new(112.0, -50.0), LTR),
            at(8.0, 0.0)
        );
        assert_eq!(
            board.value_at(tue, Point::new(112.0, 999.0), LTR),
            at(14.0, 0.0)
        );
        let flat = Rect::new(100.0, 0.0, 100.0, 0.0);
        assert_eq!(
            board.value_at(flat, Point::new(112.0, 31.0), LTR),
            at(8.0, 0.0)
        );

        let (board, _) = rooms();
        let atlas = room_boxes()[0].1;
        assert_eq!(
            board.value_at(atlas, Point::new(100.0, 0.0), LTR),
            at(10.0, 30.0)
        );
        assert_eq!(
            board.value_at(atlas, Point::new(100.0, 0.0), RTL),
            at(15.0, 30.0)
        );
    }

    #[test]
    fn right_to_left_on_the_x_axis_counts_a_drag_from_the_right() {
        let (mut board, bookings) = rooms();
        let boxes = room_boxes();
        let held = Point::new(480.0 - 57.0, 20.0);
        let id = board
            .press_span(&bookings, &"standup", None, &boxes, held, RTL)
            .id
            .unwrap();
        board.drag_to(&bookings, id, Point::new(held.x - 60.0, 20.0), &boxes, RTL);
        let made = committed(board.end(&bookings, id, DragEnd::Commit));
        assert_eq!(made.span, Span::new("Atlas", at(10.0, 30.0), at(12.0, 0.0)));
    }

    #[test]
    fn a_step_that_isnt_above_zero_leaves_values_off_the_grid_and_moves_no_arrow() {
        let board: Board = Spans::new(Options {
            step: 0.0,
            ..Options::default()
        });
        let bookings = vec![booking("a", "t", 10.0, 20.0)];
        let right = board.on_key(&bookings, &"a", &press(KeyName::Down), LTR, &[]);
        assert_eq!((right.handled, right.change), (true, None));
        let rect = Rect::new(0.0, 0.0, 10.0, 300.0);
        assert_eq!(
            board.value_at(rect, Point::new(0.0, 100.0), LTR),
            100.0 / 300.0 * 100.0
        );
    }

    #[test]
    fn values_snap_with_javascripts_arithmetic() {
        assert_eq!(on_grid(0.15, 0.0, 0.1, js_round), 0.2);
        assert_eq!(on_grid(0.1 + 0.2, 0.0, 0.1, js_round), 0.3);
        assert_eq!(on_grid(7.0, 1.0, 2.0, js_round), 7.0);
        assert_eq!(on_grid(6.0, 1.0, 2.0, f64::floor), 5.0);
        assert_eq!(on_grid(6.0, f64::NEG_INFINITY, 4.0, js_round), 8.0);
        assert_eq!(on_grid(5.0, 0.0, f64::NAN, js_round), 5.0);

        assert_eq!(js_round(2.5), 3.0);
        assert_eq!(js_round(-2.5), -2.0);
        assert!(js_round(-0.5).is_sign_negative());
        assert_eq!(js_to_fixed(0.125, 2), 0.13);
        assert_eq!(js_to_fixed(2.5, 0), 3.0);
        assert_eq!(js_to_fixed(-2.5, 0), -3.0);
        assert_eq!(js_to_fixed(1.005, 2), 1.0);
        assert!(js_to_fixed(-0.0, 2).is_sign_positive());
        assert_eq!(
            js_to_precision_15(123_456_789_012_344.5),
            123_456_789_012_345.0
        );
        assert_eq!(
            js_to_precision_15(-123_456_789_012_344.5),
            -123_456_789_012_345.0
        );
        assert_eq!(js_to_precision_15(999_999_999_999_999.5), 1e15);
        assert_eq!(js_to_precision_15(1.4999999999999998), 1.5);
        assert!(js_to_precision_15(f64::NAN).is_nan());
        assert_eq!(js_min(-0.0, 0.0).to_bits(), (-0.0f64).to_bits());
        assert_eq!(js_max(-0.0, 0.0).to_bits(), 0.0f64.to_bits());
        assert!(js_max(1.0, f64::NAN).is_nan());
    }

    #[test]
    fn the_range_wins_over_the_grid_and_over_min_size() {
        let boxes = [("Mon", Rect::new(0.0, 0.0, 100.0, 100.0))];
        let none: Vec<Booking> = Vec::new();
        let mut board = Board::new(Options {
            step: 10.0,
            min_size: Some(20.0),
            ..Options::default()
        });
        let id = board
            .press_track(&none, &"Mon", &boxes, Point::new(50.0, 91.0), LTR, |_| {
                Some("new")
            })
            .id
            .unwrap();
        board.drag_to(&none, id, Point::new(50.0, 100.0), &boxes, LTR);
        let drawn = committed(board.end(&none, id, DragEnd::Commit));
        assert_eq!(drawn.span, Span::new("Mon", 90.0, 100.0));

        let mut board = Board::new(Options {
            step: 30.0,
            ..Options::default()
        });
        let bookings = vec![booking("gym", "Mon", 30.0, 60.0)];
        let to = [Point::new(50.0, 100.0)];
        let held = Point::new(50.0, 45.0);
        let ending = drag_span(&mut board, &bookings, &boxes, "gym", None, held, &to);
        assert_eq!(committed(ending).span, Span::new("Mon", 70.0, 100.0));
    }

    #[test]
    fn once_the_app_removes_the_dragged_span_nothing_says_it_went_back() {
        let (mut board, mut bookings) = rooms();
        let boxes = room_boxes();
        let held = Point::new(57.0, 20.0);
        for ends in ["release cancelled", "cancel from code", "another press"] {
            let id = board
                .press_span(&bookings, &"standup", None, &boxes, held, LTR)
                .id
                .unwrap();
            board.drag_to(&bookings, id, Point::new(117.0, 20.0), &boxes, LTR);
            let standup = bookings.remove(0);
            let heard = match ends {
                "release cancelled" => match board.end(&bookings, id, DragEnd::Cancel) {
                    Some(Ending::PutBack(message)) => Some(message),
                    _ => None,
                },
                "cancel from code" => board.cancel(&bookings),
                _ => {
                    let at = Point::new(5.0, 60.0);
                    let pressed = board.press_track(&bookings, &"Birch", &boxes, at, LTR, |_| None);
                    pressed.interrupted
                }
            };
            assert_eq!(heard, None, "{ends}");
            assert_eq!(board.drag_id(), None, "{ends}");
            bookings.insert(0, standup);
        }
    }

    #[test]
    fn proposal_is_the_span_press_track_hands_create() {
        let (mut board, bookings) = rooms();
        let boxes = room_boxes();
        let from = Point::new(0.05 * 480.0, 60.0);
        let proposal = board.proposal(&"Birch", &boxes, from, LTR);
        let mut handed = None;
        board.press_track(&bookings, &"Birch", &boxes, from, LTR, |span| {
            handed = Some(span.clone());
            None
        });
        assert_eq!(proposal, handed);
        assert_eq!(
            proposal,
            Some(Span::new("Birch", at(9.0, 0.0), at(9.0, 30.0)))
        );
        let nowhere = Point::new(f64::NAN, 60.0);
        assert_eq!(board.proposal(&"Birch", &boxes, nowhere, LTR), None);
    }
}
