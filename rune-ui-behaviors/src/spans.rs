use std::collections::{HashMap, HashSet};
use std::fmt::Display;
use std::rc::Rc;

use rune::{Cursor, Cx, Drag, El, KeyEvent, LiveRegion, Phase, Tx, el};
use ui_behaviors::drag::{DragEnd, DragId};
use ui_behaviors::spans::{
    Action, Axis, Change, Edge, Ending, Heard, Lane, Message, Options, Patch, Span, Target,
    Timeline, stack_spans,
};
use ui_behaviors::{KeyName, LayoutDirection, Point, Rect, Spans as Model};

use crate::js;
use crate::keys::{self, Keys};
use crate::lens::Lens;

/// One span, for the kit's renderer.
#[non_exhaustive]
pub struct SpanView<'a, K, T> {
    /// The span's key.
    pub key: &'a K,
    /// Where the adapter draws it: where a pointer drags it, else where the app holds it.
    pub span: &'a Span<T>,
    /// The name a reader hears for it, from [`Spans::label`].
    pub label: &'a str,
    /// It takes no key and no drag.
    pub disabled: bool,
    /// What a pointer does to it, as vercel's `data-dragging`, `data-resizing` and
    /// `data-drawing`.
    pub action: Option<Action>,
    /// Its lane among the spans it overlaps, with [`Spans::stacked`]. Lane 0 of 0 without.
    pub lane: Lane,
}

/// One track, for the kit's renderer.
#[non_exhaustive]
pub struct SpanTrackView<'a, T> {
    /// The track.
    pub track: &'a T,
    /// The name a reader hears for it, from [`Spans::track_label`].
    pub label: &'a str,
}

/// One edge of a span, which a press resizes the span from, for the kit's renderer.
#[non_exhaustive]
pub struct SpanEdgeView<'a, K> {
    /// The key of the span the edge is on.
    pub key: &'a K,
    /// Which edge it is.
    pub edge: Edge,
    /// A pointer drags it.
    pub resizing: bool,
}

type Key<B> = <B as ui_behaviors::Collection>::Key;
type Track<B> = <B as Timeline>::Track;
type Placed<B> = (Key<B>, Span<Track<B>>);
type SpanRender<S, K, T> = Rc<dyn for<'a> Fn(&S, &SpanView<'a, K, T>) -> El>;
type TrackRender<S, T> = Rc<dyn for<'a> Fn(&S, &SpanTrackView<'a, T>) -> El>;
type EdgeRender<S, K> = Rc<dyn for<'a> Fn(&S, &SpanEdgeView<'a, K>) -> El>;
type Order<S, T> = Rc<dyn Fn(&S) -> Vec<T>>;
type Label<S, K, T> = Rc<dyn Fn(&S, &K, &Span<T>) -> String>;
type TrackLabel<S, T> = Rc<dyn Fn(&S, &T) -> String>;
type MessageWords<S, K, T> = Rc<dyn Fn(&S, &Message<K, T>, &str) -> String>;
type Create<S, K, T> = Rc<dyn Fn(&S, &Span<T>) -> Option<K>>;
type OnChange<S, K, T> = Rc<dyn Fn(&mut S, Change<K, T>, &mut Tx) -> bool>;

const DEFAULT_GRIP_POINTS: f32 = 6.0;

/// Ranges on tracks that the user draws, moves and resizes, as events in a week's days or
/// bookings in rooms' timelines, over the spans `B` in the app's root state `S`, with its
/// [`ui_behaviors::Spans`] stored by the app. The app holds the spans, and each change the user
/// makes reaches [`Spans::on_change`] as one change. A cheap descriptor: build it where needed,
/// in `view` and in a handler.
///
/// [`Spans::view`] gives one element per track, in the order [`Spans::new`] names them, for the
/// app to lay out and size. Each track is a `group` named by [`Spans::track_label`], as vercel's
/// examples name a room or a day. It holds its spans, each placed from its range along the axis
/// and its lane across it, from the track's top left corner, whatever the layout direction. Each
/// span is a `group` named by [`Spans::label`], vercel's `label`, and a Tab stop with real
/// focus, as vercel's examples make each span a focusable element with a name. No WAI-ARIA
/// pattern covers ranges on tracks. A `group` is what Rune names a focusable element with a
/// name and no action of its own, as the [`Move`](crate::Move) adapter has its items. A span
/// has no press of its own, so an assistive Click does nothing, as a click on vercel's span
/// does nothing.
///
/// `ui-behaviors` owns a span's keys ([`ui_behaviors::spans`]). The arrows along the axis move
/// it by the step, Shift with them moves its end, the arrows across move it to the track before
/// or after in the tracks' order, and Delete or Backspace delete it. Every other key reaches the
/// app. Focus stays on a span an arrow moves to another track, as Rune keeps focus on an element
/// by its key when it moves into another unkeyed parent. A deleted span's focus goes to the next
/// Tab stop. A disabled span reads as disabled, stays a Tab stop and takes no key and no drag.
/// While no drag is open, its press, a touch pan from it and Escape go on to the app and the
/// page.
///
/// A press on a span focuses it, without the ring, as a browser's press focuses an element with
/// a tab index, and so does a press on one of its edges. A disabled span is no exception. Once
/// the pointer travels 3 points, a press on a span moves it, along its track and to the track
/// under the pointer, and a press on an edge ([`Spans::edges`]) resizes it from that edge. Each
/// edge lies at its own end of the span and reaches [`Spans::grip`] points inward, as vercel's
/// examples place theirs. On a span shorter than one edge, each edge reaches past the other end,
/// so a span of length 0 keeps both. Such an edge reaches over what lies past the span, as
/// vercel's does, and where edges overlap, the span drawn later takes the press. So a span of
/// length 0 drawn after a span that ends where it starts covers that span's end edge, and a
/// span of length 0 at the start of the range has its end edge before the track, where the
/// window's edge can cut it off. The keys still resize both. The body takes a press where no
/// edge lies, so only a span longer than its edges has one, 12 points with both edges at the
/// default grip. With [`Spans::create`], a press on an empty stretch of a track draws a span
/// there, and keeps focus where it was, as vercel's `preventDefault` does. A click there,
/// released before the threshold, makes a span [`Options::size`] long when that is set. The
/// span is drawn where the pointer puts it, on the step's grid and inside the options' range
/// and sizes, and a release commits what the last move drew. The range wins over the grid and
/// over [`Options::min_size`], as [`ui_behaviors::spans`] says. Escape, a window blur, a modal
/// opening or the pressed element leaving the view cancel the drag and put the span back, as
/// Rune ends it with a cancelled release. Once the app removed the span, that cancel says
/// nothing. A press on any span or track while a drag is still open cancels that drag first, as
/// in vercel. Touch drags at once.
///
/// What a reader hears after a change the app takes is said politely, as vercel's `announce`
/// says it: "Added New, Birch, 9:00 to 10:30.", "Deleted Standup, Atlas, 9:30 to 11:00.",
/// "Put back Gym, Mon 9:00 to 10:00." for a cancelled move or resize, and the label alone for a
/// move or a resize. These are vercel's words, which [`Spans::message`] replaces. A refused
/// change says nothing, as in vercel.
///
/// Each span's element key is `scope/row/` followed by its key's `Display` text, as in every
/// adapter in this crate. Its edges' keys are `scope/row-start/` and `scope/row-end/` followed by
/// the same text, so no span's key equals another's edge's. Keys must display uniquely, and so
/// must tracks. A track takes no key, and the app keys nothing it
/// wraps a track in. Rune ties a drag to the keys on the path to the element pressed, and a key
/// on a track would change that path when a span moves to another track, which cancels the
/// drag. Inside each track an inert element keyed `scope/track/` and the track's `Display` text
/// spans the track, out of the accessibility tree, which the adapter measures the track by.
///
/// The adapter reads where a pointer is from where layout puts the element the pointer pressed,
/// as the last frame laid it out. So the app draws all tracks in one scroll area, or in none,
/// and under one scale. Each span changes place at once (`El::instant_changes`), so a press
/// lands where the span is drawn.
///
/// The track takes `role`, `label`, `on_drag`, `preserve_focus_on_press` and touch drags at once
/// when it draws, and holds its spans after the kit's children. The span takes `key`, `role`,
/// `label`, `focusable`, `focus_return`, `instant_changes`, its absolute place and size,
/// `unmirrored`, `on_key`, `aria_disabled`, and when enabled `on_drag`, the grab cursor and
/// touch drags at once. It holds its edges after the kit's children. An edge takes `key`,
/// `a11y_hidden`, its absolute place and size, `unmirrored`, `on_drag`, a resize cursor and
/// touch drags at once. A disabled span takes `on_drag` only while a drag is open, to hear a
/// press that cancels it, and a track that doesn't draw likewise. The kit's looks set none of
/// those.
///
/// A view costs O(n) in the spans plus O(t) in the tracks. With [`Spans::stacked`] it adds
/// [`ui_behaviors::spans::stack_spans`], O(n log n) plus O(n) for each lane a track needs at
/// once. It reads each track's laid out rect with `Cx::layout`, which scrolling doesn't change,
/// and reads no span's. A key, a press, a pointer move and a release each cost O(n) plus O(t),
/// and the label of the span a reader hears about.
///
/// Where this differs from vercel:
///
/// - The adapter places each span with its absolute place and size in points, from the track's
///   laid out size. Vercel's `spanStyle` writes percentages rounded to a hundredth of a percent,
///   and `--span-start` and `--span-size`. The kit sees [`SpanView::action`], vercel's
///   `data-dragging`, `data-resizing` and `data-drawing`, and [`SpanView::span`].
/// - The adapter places each edge and gives it Rune's `ResizeNs` or `ResizeEw` cursor. Vercel
///   leaves that to the app's CSS and its `data-span-edge` elements, which its examples place 6
///   points long at their own end of the span. On a span shorter than two edges, the two edges
///   here meet at its middle, so a press reaches each. Vercel's end edge lies over its start
///   edge there, and on a span exactly one edge long it hides the start edge.
/// - A press on a track that draws keeps focus where it was even when [`Spans::create`] names
///   no span. Vercel's lets focus go then.
/// - A deleted span's focus goes to the next Tab stop, as Rune moves focus from an element that
///   leaves the view. Vercel's goes to the page.
/// - A window blur, a modal opening and the pressed element leaving the view cancel a drag, as
///   Rune ends it. Vercel's drag keeps going through a window blur, and its edit example cancels
///   it from its own blur listener. Escape also cancels a press still within the threshold,
///   which vercel's ignores until the drag starts.
/// - A touch on a span or a track cancels a mouse drag still open, as Rune hands the pointer to
///   the touch, and says so for a move or a resize. Rune first moves the mouse's drag to where
///   the touch lands, then presses there. Rune doesn't say whether a drag comes from a mouse or
///   a touch, so a touch elsewhere moves the mouse's span as the mouse would. Off the board the
///   touch drags it and its lift commits. On an element with a press of its own, such as a
///   focusable one, Rune sends the drag no more events, and the span stays drawn where the touch
///   landed. The drag stays open until the next press on a span or a track, Escape on a span,
///   or [`Spans::cancel`], and until then the spans take no other key. Rune takes Escape itself
///   while it holds a drag, so Escape reaches a span only once Rune lets go, and it puts the
///   span back as a cancel does. Vercel refuses the touch and keeps the mouse's drag to its
///   release.
/// - A drag scrolls nothing. Vercel's auto-scroll near a scroll area's edge is left out, and a
///   scroll during a drag moves the span with the next pointer move.
/// - A release away from the last move reaches the drag as a move to that point, then the
///   release, as in the [`Move`](crate::Move) adapter.
pub struct Spans<S, B: Timeline + ?Sized> {
    wiring: Wiring<S, B>,
    span: SpanRender<S, Key<B>, Track<B>>,
    track: TrackRender<S, Track<B>>,
    edge: EdgeRender<S, Key<B>>,
    track_label: TrackLabel<S, Track<B>>,
    edges: &'static [Edge],
    grip: f32,
    stacked: bool,
}

struct Wiring<S, B: Timeline + ?Sized> {
    keys: Keys,
    lens: Lens<S, B, Model<Key<B>, Track<B>>>,
    order: Order<S, Track<B>>,
    label: Label<S, Key<B>, Track<B>>,
    message: MessageWords<S, Key<B>, Track<B>>,
    create: Option<Create<S, Key<B>, Track<B>>>,
    on_change: Option<OnChange<S, Key<B>, Track<B>>>,
}

impl<S, B: Timeline + ?Sized> Clone for Wiring<S, B> {
    fn clone(&self) -> Self {
        Wiring {
            keys: self.keys,
            lens: self.lens,
            order: self.order.clone(),
            label: self.label.clone(),
            message: self.message.clone(),
            create: self.create.clone(),
            on_change: self.on_change.clone(),
        }
    }
}

struct Board<T> {
    boxes: Vec<(T, Rect)>,
    dir: LayoutDirection,
}

struct Grip<K, T> {
    on: Target<K, T>,
    origin: Option<Point>,
}

impl<S: 'static, B> Spans<S, B>
where
    B: Timeline + ?Sized + 'static,
    Key<B>: Display + 'static,
    Track<B>: Display + 'static,
{
    /// `scope` keys the spans and their tracks' frames; unique in the window. A debug build
    /// panics on a scope that holds a `/` or ends in `-popup`, `-start`, `-end` or `-tooltip`.
    /// `tracks` gives the tracks in the order the arrows across go through them and
    /// [`Spans::view`] gives them, as vercel's `tracks`. A span on a track it doesn't list isn't
    /// drawn.
    pub fn new(
        scope: &'static str,
        lens: Lens<S, B, Model<Key<B>, Track<B>>>,
        tracks: impl Fn(&S) -> Vec<Track<B>> + 'static,
    ) -> Self {
        Spans {
            wiring: Wiring {
                keys: Keys::new(scope),
                lens,
                order: Rc::new(tracks),
                label: Rc::new(|_, _, span| default_label(span)),
                message: Rc::new(|_, message, label| words(message, label)),
                create: None,
                on_change: None,
            },
            span: Rc::new(|_, _| el()),
            track: Rc::new(|_, _| el()),
            edge: Rc::new(|_, _| el()),
            track_label: Rc::new(|_, track| track.to_string()),
            edges: &[Edge::Start, Edge::End],
            grip: DEFAULT_GRIP_POINTS,
            stacked: false,
        }
    }

    /// The kit's look for one span, which the adapter places and sizes. It paints
    /// [`SpanView::action`] and [`SpanView::disabled`]. Default: an empty element.
    pub fn span(
        mut self,
        render: impl for<'a> Fn(&S, &SpanView<'a, Key<B>, Track<B>>) -> El + 'static,
    ) -> Self {
        self.span = Rc::new(render);
        self
    }

    /// The kit's look for one track, which the app sizes and places. Default: an empty element.
    pub fn track(
        mut self,
        render: impl for<'a> Fn(&S, &SpanTrackView<'a, Track<B>>) -> El + 'static,
    ) -> Self {
        self.track = Rc::new(render);
        self
    }

    /// The kit's look for one edge, which the adapter places and sizes. Default: an empty
    /// element.
    pub fn edge(
        mut self,
        render: impl for<'a> Fn(&S, &SpanEdgeView<'a, Key<B>>) -> El + 'static,
    ) -> Self {
        self.edge = Rc::new(render);
        self
    }

    /// The edges a press resizes a span from, as the `data-span-edge` elements vercel's examples
    /// put in a span. Default: both.
    pub fn edges(mut self, edges: &'static [Edge]) -> Self {
        self.edges = edges;
        self
    }

    /// How long each edge is, in points, from its own end of the span inward, as vercel's
    /// examples' CSS places `data-span-edge`. With both edges on a span shorter than two edges,
    /// the edges meet at its middle. On a span shorter than one edge, each edge reaches past the
    /// other end. The start edge then runs from the middle to `points` past the start, and the
    /// end edge from `points` before the end to the middle. Default: 6, as vercel's examples.
    pub fn grip(mut self, points: f32) -> Self {
        self.grip = points;
        self
    }

    /// Spans that overlap share their track's breadth, each in its lane from
    /// [`ui_behaviors::spans::stack_spans`], as vercel's week example lays them out. Default:
    /// each span takes the whole breadth.
    pub fn stacked(mut self) -> Self {
        self.stacked = true;
        self
    }

    /// The name a reader hears for span `key` where it lies at `span`, as vercel's `label`. A
    /// drawn span's key is one the app's spans don't hold yet. Default: vercel's, the track, the
    /// start and the end, as "Atlas, 570 to 660".
    pub fn label(
        mut self,
        words: impl Fn(&S, &Key<B>, &Span<Track<B>>) -> String + 'static,
    ) -> Self {
        self.wiring.label = Rc::new(words);
        self
    }

    /// The name a reader hears for a track. Default: its `Display` text.
    pub fn track_label(mut self, words: impl Fn(&S, &Track<B>) -> String + 'static) -> Self {
        self.track_label = Rc::new(words);
        self
    }

    /// The words a reader hears for `message`, with `label` the label of the span where the
    /// message puts it. Default: vercel's English, as [`Spans`] lists.
    pub fn message(
        mut self,
        words: impl Fn(&S, &Message<Key<B>, Track<B>>, &str) -> String + 'static,
    ) -> Self {
        self.wiring.message = Rc::new(words);
        self
    }

    /// A press on an empty stretch of a track draws a span, which `create` names with a new key
    /// for the step the press falls in, or `None` to draw nothing, as vercel's `create`. Default:
    /// a press on a track draws nothing.
    pub fn create(
        mut self,
        create: impl Fn(&S, &Span<Track<B>>) -> Option<Key<B>> + 'static,
    ) -> Self {
        self.wiring.create = Some(Rc::new(create));
        self
    }

    /// Called with each change a drop, a click, a key or [`Spans::update`] and
    /// [`Spans::remove`] make. The app applies it and returns `true`, or keeps its spans and
    /// returns `false`, which a reader hears nothing for. A [`Action::Draw`] adds the span, a
    /// [`Action::Delete`] removes it, and the others put it at [`Change::span`]. Without it,
    /// nothing changes.
    pub fn on_change(
        mut self,
        on_change: impl Fn(&mut S, Change<Key<B>, Track<B>>, &mut Tx) -> bool + 'static,
    ) -> Self {
        self.wiring.on_change = Some(Rc::new(on_change));
        self
    }

    /// Changes span `key` at once, as vercel's `update`, and says so as a move. Whether the
    /// app took it. O(n) in the spans.
    pub fn update(&self, s: &mut S, key: &Key<B>, patch: Patch<Track<B>>, tx: &mut Tx) -> bool {
        let (timeline, model) = (self.wiring.lens.read)(s);
        match model.update(timeline, key, patch) {
            Some(change) => self.wiring.offer_and_announce(s, change, tx),
            None => false,
        }
    }

    /// Deletes span `key` at once, as vercel's `remove`, and says so. Whether the app took it.
    /// O(n) in the spans.
    pub fn remove(&self, s: &mut S, key: &Key<B>, tx: &mut Tx) -> bool {
        let (timeline, model) = (self.wiring.lens.read)(s);
        match model.remove(timeline, key) {
            Some(change) => self.wiring.offer_and_announce(s, change, tx),
            None => false,
        }
    }

    /// Ends a pointer's drag and puts its span back, as vercel's `cancel`, and says so for a
    /// move or a resize that had started, unless the app removed the span. Rune's drag goes on to
    /// its release, which changes nothing.
    pub fn cancel(&self, s: &mut S, tx: &mut Tx) {
        let (timeline, model) = (self.wiring.lens.split)(s);
        if let Some(message) = model.cancel(timeline) {
            self.wiring.say(s, &message, tx);
        }
    }

    /// Each track, in the order [`Spans::new`] names them, holding its spans. `dir` is the
    /// window's layout direction, which places a span along [`Axis::X`] and its lane along
    /// [`Axis::Y`] from the right, and reads the arrows. `cx` reads each track's laid out rect.
    pub fn view(&self, s: &S, cx: &Cx<S>, dir: LayoutDirection) -> Vec<(Track<B>, El)> {
        let keys = self.wiring.keys;
        let (timeline, model) = (self.wiring.lens.read)(s);
        let order = (self.wiring.order)(s);
        let rects: Vec<Option<Rect>> = (order.iter())
            .map(|track| cx.layout(&frame_key(keys, track)).map(Rect::from_xywh_f32))
            .collect();
        let boxes: Vec<(Track<B>, Rect)> = (order.iter().zip(&rects))
            .filter_map(|(track, rect)| Some((track.clone(), (*rect)?)))
            .collect();
        let board = Rc::new(Board { boxes, dir });
        let shown = model.shown(timeline);
        let draft = model.draft(timeline);
        let lanes = self.stacked.then(|| stack_spans(&shown));
        let open = model.drag_id().is_some();
        let disabled: HashSet<Key<B>> = (0..timeline.len())
            .filter(|&i| timeline.disabled(i))
            .map(|i| timeline.key(i))
            .collect();
        let mut on_track: HashMap<&Track<B>, Vec<&Placed<B>>> = HashMap::new();
        for entry in &shown {
            on_track.entry(&entry.1.track).or_default().push(entry);
        }
        let options = model.options();
        (order.iter().zip(rects))
            .map(|(track, rect)| {
                let spans = on_track.remove(track).unwrap_or_default();
                let built = spans.into_iter().map(|(key, span)| {
                    let view = SpanView {
                        key,
                        span,
                        label: &(self.wiring.label)(s, key, span),
                        disabled: disabled.contains(key),
                        action: (draft.as_ref()).filter(|d| d.key == *key).map(|d| d.action),
                        lane: lanes
                            .as_ref()
                            .and_then(|l| l.get(key))
                            .copied()
                            .unwrap_or_default(),
                    };
                    self.span_element(s, &view, rect, options, &board, open)
                });
                let label = (self.track_label)(s, track);
                let view = SpanTrackView {
                    track,
                    label: &label,
                };
                let mut element = (self.track)(s, &view)
                    .role("group")
                    .label(label.clone())
                    .child(frame(keys, track))
                    .children(built.collect::<Vec<_>>());
                let draws = self.wiring.create.is_some();
                if draws {
                    element = element.preserve_focus_on_press(true).touch_drags_at_once();
                }
                if draws || open {
                    let grip = Grip {
                        on: Target::Track(track.clone()),
                        origin: rect.map(|r| Point::new(r.x, r.y)),
                    };
                    element = self.draggable(element, grip, &board);
                }
                (track.clone(), element)
            })
            .collect()
    }

    fn span_element(
        &self,
        s: &S,
        view: &SpanView<'_, Key<B>, Track<B>>,
        track: Option<Rect>,
        options: Options,
        board: &Rc<Board<Track<B>>>,
        open: bool,
    ) -> El {
        let keys = self.wiring.keys;
        let place = track.map(|t| place(view.span, view.lane, (t.w, t.h), options, board.dir));
        let at = place.unwrap_or_default();
        let origin = track
            .zip(place)
            .map(|(t, p)| Point::new(t.x + p.x, t.y + p.y));
        let (on_key, key, dir) = (self.wiring.clone(), view.key.clone(), board.dir);
        let mut item = (self.span)(s, view)
            .key(keys.row(view.key))
            .role("group")
            .label(view.label.to_owned())
            .focusable(true)
            .focus_return(keys.row(view.key))
            .instant_changes()
            .absolute(at.x as f32, at.y as f32)
            .size(at.w as f32, at.h as f32)
            .unmirrored()
            .on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| on_key.key(s, &key, ev, dir, tx));
        if view.disabled {
            item = item.aria_disabled(true);
            if !open {
                return item;
            }
        } else {
            let both = self.edges.contains(&Edge::Start) && self.edges.contains(&Edge::End);
            let edges = (self.edges.iter()).map(|&edge| {
                let shape = EdgeShape {
                    edge,
                    grip: self.grip,
                    both,
                    axis: options.axis,
                    dir: board.dir,
                };
                self.edge_element(s, view, shape, at, origin, board)
            });
            item = item
                .cursor(Cursor::Grab)
                .touch_drags_at_once()
                .children(edges.collect::<Vec<_>>());
        }
        let grip = Grip {
            on: Target::Span(view.key.clone()),
            origin,
        };
        self.draggable(item, grip, board)
    }

    fn edge_element(
        &self,
        s: &S,
        on: &SpanView<'_, Key<B>, Track<B>>,
        shape: EdgeShape,
        span: Rect,
        origin: Option<Point>,
        board: &Rc<Board<Track<B>>>,
    ) -> El {
        let edge = shape.edge;
        let view = SpanEdgeView {
            key: on.key,
            edge,
            resizing: on.action == Some(Action::Resize)
                && self.pressed_edge(s, on.key) == Some(edge),
        };
        let at = shape.rect(span);
        let cursor = match shape.axis {
            Axis::X => Cursor::ResizeEw,
            Axis::Y => Cursor::ResizeNs,
        };
        let element = (self.edge)(s, &view)
            .key(edge_key(self.wiring.keys, on.key, edge))
            .a11y_hidden()
            .absolute(at.x as f32, at.y as f32)
            .size(at.w as f32, at.h as f32)
            .unmirrored()
            .cursor(cursor)
            .touch_drags_at_once();
        let grip = Grip {
            on: Target::Edge(on.key.clone(), edge),
            origin: origin.map(|o| Point::new(o.x + at.x, o.y + at.y)),
        };
        self.draggable(element, grip, board)
    }

    fn pressed_edge(&self, s: &S, key: &Key<B>) -> Option<Edge> {
        let (_, model) = (self.wiring.lens.read)(s);
        match model.pressed() {
            Some(Target::Edge(k, edge)) if k == key => Some(*edge),
            _ => None,
        }
    }

    fn draggable(
        &self,
        element: El,
        grip: Grip<Key<B>, Track<B>>,
        board: &Rc<Board<Track<B>>>,
    ) -> El {
        let (wiring, board) = (self.wiring.clone(), board.clone());
        element.on_drag(move |s: &mut S, d: &mut Drag, tx: &mut Tx| {
            wiring.drag(s, &grip, &board, d, tx)
        })
    }
}

impl<S: 'static, B> Wiring<S, B>
where
    B: Timeline + ?Sized + 'static,
    Key<B>: Display + 'static,
    Track<B>: Display + 'static,
{
    fn key(
        &self,
        s: &mut S,
        on: &Key<B>,
        ev: &KeyEvent,
        dir: LayoutDirection,
        tx: &mut Tx,
    ) -> bool {
        let Some(press) = keys::press(ev, tx) else {
            return false;
        };
        if press.key == KeyName::Escape {
            let (timeline, model) = (self.lens.split)(s);
            if model.drag_id().is_some() {
                tx.instant();
                if let Some(message) = model.cancel(timeline) {
                    self.say(s, &message, tx);
                }
                return true;
            }
        }
        let order = (self.order)(s);
        let (timeline, model) = (self.lens.read)(s);
        let out = model.on_key(timeline, on, &press, dir, &order);
        let took = match out.change.clone() {
            Some(change) => self.offer_and_announce(s, change, tx),
            None => false,
        };
        out.stops(took)
    }

    fn pressed(&self, s: &S, on: &Target<Key<B>, Track<B>>) -> Option<DragId> {
        let (_, model) = (self.lens.read)(s);
        (model.pressed() == Some(on)).then(|| model.drag_id())?
    }

    fn drag(
        &self,
        s: &mut S,
        grip: &Grip<Key<B>, Track<B>>,
        board: &Board<Track<B>>,
        d: &Drag,
        tx: &mut Tx,
    ) {
        tx.instant();
        let Some(origin) = grip.origin else {
            return;
        };
        let at = Point::new(origin.x + f64::from(d.x), origin.y + f64::from(d.y));
        let (boxes, dir) = (&board.boxes[..], board.dir);
        match d.phase {
            Phase::Down => {
                let pressed = match &grip.on {
                    Target::Track(track) => {
                        let (_, model) = (self.lens.read)(s);
                        let proposal = model.proposal(track, boxes, at, dir);
                        let create = self.create.as_ref();
                        let key = create
                            .zip(proposal)
                            .and_then(|(create, span)| create(s, &span));
                        let (timeline, model) = (self.lens.split)(s);
                        model.press_track(timeline, track, boxes, at, dir, |_| key)
                    }
                    Target::Span(key) => {
                        let (timeline, model) = (self.lens.split)(s);
                        model.press_span(timeline, key, None, boxes, at, dir)
                    }
                    Target::Edge(key, edge) => {
                        tx.focus(self.keys.row(key), false);
                        let (timeline, model) = (self.lens.split)(s);
                        model.press_span(timeline, key, Some(*edge), boxes, at, dir)
                    }
                };
                if let Some(message) = pressed.interrupted {
                    self.say(s, &message, tx);
                }
            }
            Phase::Move => {
                let Some(id) = self.pressed(s, &grip.on) else {
                    return;
                };
                let (timeline, model) = (self.lens.split)(s);
                model.drag_to(timeline, id, at, boxes, dir);
            }
            Phase::Up => {
                let Some(id) = self.pressed(s, &grip.on) else {
                    return;
                };
                let end = match d.cancelled() {
                    true => DragEnd::Cancel,
                    false => DragEnd::Commit,
                };
                let (timeline, model) = (self.lens.split)(s);
                match model.end(timeline, id, end) {
                    Some(Ending::Change(change)) => {
                        self.offer_and_announce(s, change, tx);
                    }
                    Some(Ending::PutBack(message)) => self.say(s, &message, tx),
                    None => {}
                }
            }
        }
    }

    fn offer_and_announce(&self, s: &mut S, change: Change<Key<B>, Track<B>>, tx: &mut Tx) -> bool {
        tx.instant();
        let Some(on_change) = &self.on_change else {
            return false;
        };
        let message = change.message();
        let before =
            (message.kind == Heard::Delete).then(|| (self.label)(s, &message.key, &message.span));
        if !on_change(s, change, tx) {
            return false;
        }
        let label = before.unwrap_or_else(|| (self.label)(s, &message.key, &message.span));
        tx.announce((self.message)(s, &message, &label), LiveRegion::Polite);
        true
    }

    fn say(&self, s: &S, message: &Message<Key<B>, Track<B>>, tx: &mut Tx) {
        tx.instant();
        let label = (self.label)(s, &message.key, &message.span);
        tx.announce((self.message)(s, message, &label), LiveRegion::Polite);
    }
}

fn place<T>(
    span: &Span<T>,
    lane: Lane,
    size: (f64, f64),
    options: Options,
    dir: LayoutDirection,
) -> Rect {
    let (w, h) = size;
    let range = match options.max - options.min {
        r if r == 0.0 || r.is_nan() => 1.0,
        r => r,
    };
    let from = (span.start - options.min) / range;
    let length = (span.end - span.start) / range;
    let (across, breadth) = match lane.lanes {
        0 => (0.0, 1.0),
        lanes => (lane.lane as f64 / lanes as f64, 1.0 / lanes as f64),
    };
    let rtl = dir == LayoutDirection::RightToLeft;
    let flip = |x: f64, w: f64, whole: f64| if rtl { whole - x - w } else { x };
    let rect = match options.axis {
        Axis::Y => Rect::new(
            flip(across * w, breadth * w, w),
            from * h,
            breadth * w,
            length * h,
        ),
        Axis::X => Rect::new(
            flip(from * w, length * w, w),
            across * h,
            length * w,
            breadth * h,
        ),
    };
    let finite = |v: f64| if v.is_finite() { v } else { 0.0 };
    Rect::new(
        finite(rect.x),
        finite(rect.y),
        finite(rect.w).max(0.0),
        finite(rect.h).max(0.0),
    )
}

#[derive(Clone, Copy)]
struct EdgeShape {
    edge: Edge,
    grip: f32,
    both: bool,
    axis: Axis,
    dir: LayoutDirection,
}

impl EdgeShape {
    fn rect(self, span: Rect) -> Rect {
        let grip = f64::from(self.grip).max(0.0);
        let length = match self.axis {
            Axis::X => span.w,
            Axis::Y => span.h,
        };
        let middle = length / 2.0;
        let (mut from, mut to) = match self.both {
            true if length < grip => (middle, grip),
            true if length < 2.0 * grip => (0.0, middle),
            _ => (0.0, grip),
        };
        if self.edge == Edge::End {
            (from, to) = (length - to, length - from);
        }
        match self.axis {
            Axis::Y => Rect::new(0.0, from, span.w, to - from),
            Axis::X if self.dir == LayoutDirection::RightToLeft => {
                Rect::new(span.w - to, 0.0, to - from, span.h)
            }
            Axis::X => Rect::new(from, 0.0, to - from, span.h),
        }
    }
}

fn frame(keys: Keys, track: &impl Display) -> El {
    el().key(frame_key(keys, track))
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .inert()
        .a11y_hidden()
}

fn frame_key(keys: Keys, track: &impl Display) -> String {
    keys.part(&format!("track/{track}"))
}

fn edge_key(keys: Keys, on: &impl Display, edge: Edge) -> String {
    let name = match edge {
        Edge::Start => "row-start",
        Edge::End => "row-end",
    };
    keys.part(&format!("{name}/{on}"))
}

fn default_label<T: Display>(span: &Span<T>) -> String {
    let (start, end) = (js::number(span.start), js::number(span.end));
    format!("{}, {start} to {end}", span.track)
}

fn words<K, T>(message: &Message<K, T>, label: &str) -> String {
    match message.kind {
        Heard::Draw => format!("Added {label}."),
        Heard::Delete => format!("Deleted {label}."),
        Heard::Cancel => format!("Put back {label}."),
        Heard::Move | Heard::Resize => format!("{label}."),
    }
}
