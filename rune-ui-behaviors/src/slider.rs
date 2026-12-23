use std::rc::Rc;

use rune::{Cx, Direction, Drag, El, KeyEvent, Phase, Tx, el};
use ui_behaviors::slider::{
    Axis, Change, ConfigError, DragEnd, DragId, Outcome, PointerPosition, Press, StepDelta, Thumb,
    ThumbId,
};
use ui_behaviors::{LayoutDirection, Slider as Model};

use crate::keys::{self, Keys, rune_dir};
use crate::lens::Lens;

/// A slider's state for the app to store: the [`ui_behaviors::Slider`] and what the adapter
/// measured and holds for a drag. Change the values with [`Slider::set_values`], which also
/// ends a drag, so the model is read-only from here.
pub struct SliderState {
    model: Model,
    drawn_track: Option<[f32; 4]>,
    capture: Option<Capture>,
}

impl SliderState {
    /// Wraps `model`, with no track measured and no drag.
    pub fn new(model: Model) -> Self {
        SliderState {
            model,
            drawn_track: None,
            capture: None,
        }
    }

    /// The model, read-only: change the values with [`Slider::set_values`].
    pub fn model(&self) -> &Model {
        &self.model
    }
}

/// The box a thumb takes input in, which the adapter places centred on its value. Default
/// 16 × 16 points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThumbSize {
    width: f32,
    height: f32,
}

/// The sizes [`ThumbSize::new`] refused: at least one is not finite or not positive.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct InvalidThumbSize {
    /// The width given, in points.
    pub width: f32,
    /// The height given, in points.
    pub height: f32,
}

impl ThumbSize {
    /// Finite and positive, in points.
    pub fn new(width: f32, height: f32) -> Result<Self, InvalidThumbSize> {
        let valid = |n: f32| n.is_finite() && n > 0.0;
        if valid(width) && valid(height) {
            Ok(ThumbSize { width, height })
        } else {
            Err(InvalidThumbSize { width, height })
        }
    }

    pub(crate) fn points(self) -> [f32; 2] {
        [self.width, self.height]
    }
}

/// Where a thumb sits at the ends of the track ([`Slider::thumb_alignment`]), as vercel's
/// `thumbAlignment`.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThumbAlignment {
    /// Centred on its value, so at the ends half of it hangs past the track (vercel's `center`).
    #[default]
    Center,
    /// Inside the track: at `min` its start edge meets the track's start, at `max` its end edge
    /// meets the track's end, and its centre moves evenly between (vercel's `edge`).
    Edge,
}

/// One thumb, for the kit's renderer and the app's words. The kit returns the thumb's look;
/// the adapter then adds key, size, place, role, name, range, value text and every handler.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct ThumbView {
    /// Its place in value order, which never changes.
    pub index: usize,
    /// Its value now.
    pub value: f64,
    /// The lowest and highest values it can move to now: its neighbours kept the gap away,
    /// else the grid's ends.
    pub min: f64,
    /// The highest value it can move to now.
    pub max: f64,
    /// Where it sits along the track, 0 at `min` and 1 at the app's `max`.
    pub fraction: f64,
    /// The slider is disabled, so every thumb is.
    pub disabled: bool,
    /// A pointer drags it.
    pub active: bool,
}

type Render<S> = Rc<dyn Fn(&S, &ThumbView) -> El>;
type Words<S> = Rc<dyn Fn(&S, &ThumbView) -> String>;
type Callback<S> = Rc<dyn Fn(&mut S, Change, &mut Tx)>;

/// A slider over the app's [`SliderState`] in its root state `S`. A cheap descriptor: build it
/// where needed, in `view` and in a handler that sets the values.
///
/// Every thumb is a Tab stop with real focus, with Full Keyboard Access on or off.
/// `ui-behaviors` owns every key through handlers on each thumb: all four arrows, Shift with an
/// arrow and the Page keys by the large step, Home and End to the thumb's own bounds. A key
/// with the primary or secondary modifier reaches the app. Rune's step handler carries only
/// assistive technology's Increment and Decrement. A value assistive technology sets lands
/// where a pointer at that value would: on the grid's nearest step, the greater of two equally
/// near, and within the thumb's bounds.
///
/// A press on the track moves the nearest thumb there and drags it; a press on a thumb drags
/// it from where it was grabbed. Either focuses that thumb without the ring. Escape or a
/// window blur cancels a drag back to the values from before the press. Touch drags at once.
///
/// A modal opening mid-drag, or the slider leaving the view while the button is held, ends the
/// drag with Rune's cancelled release, which cancels it as Escape does. A drag still open at
/// the next press, key or assistive-technology step is cancelled first, through
/// [`Slider::on_change`], and then that input acts.
///
/// [`Slider::on_change`] hears every change live. [`Slider::on_commit`] hears a released
/// drag that changed the values, a released or blurred keyboard gesture that changed them, and
/// every assistive-technology step that did. A held repeating key changes live on each repeat
/// and commits once when the key comes up or focus leaves the thumb.
pub struct Slider<S> {
    wiring: Wiring<S>,
    size: ThumbSize,
    alignment: ThumbAlignment,
    render: Render<S>,
    label: Option<Words<S>>,
    value_text: Option<Words<S>>,
}

struct Wiring<S> {
    keys: Keys,
    lens: Lens<S, (), SliderState>,
    change: Option<Callback<S>>,
    commit: Option<Callback<S>>,
}

impl<S> Clone for Wiring<S> {
    fn clone(&self) -> Self {
        Wiring {
            keys: self.keys,
            lens: self.lens,
            change: self.change.clone(),
            commit: self.commit.clone(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Projection {
    axis: Axis,
    origin: f32,
    extent: f32,
}

impl Projection {
    /// The span a thumb's centre travels on `track` as drawn: `share` of its length in from each
    /// end, so it holds whatever scale the track is drawn at.
    fn new(track: [f32; 4], axis: Axis, share: f32) -> Option<Self> {
        let (start, length) = match axis {
            Axis::Horizontal(_) => (track[0], track[2]),
            Axis::Vertical => (track[1], track[3]),
        };
        let (origin, extent) = (start + share * length, length * (1.0 - 2.0 * share));
        (origin.is_finite() && extent.is_finite() && extent > 0.0).then_some(Projection {
            axis,
            origin,
            extent,
        })
    }

    fn position(self, point: [f32; 2]) -> Option<PointerPosition> {
        let along = match self.axis {
            Axis::Horizontal(_) => point[0],
            Axis::Vertical => point[1],
        };
        self.axis
            .pointer(f64::from(along - self.origin) / f64::from(self.extent))
    }
}

#[derive(Clone, Copy, Debug)]
struct Capture {
    drag: DragId,
    hit: Hit,
    projection: Projection,
}

#[derive(Clone, Copy)]
struct ThumbLayout<'a> {
    name: &'a str,
    dir: LayoutDirection,
    layout_size: [f32; 2],
    thumbs: usize,
    inset: f32,
    share: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Hit {
    Track,
    Thumb(ThumbId),
}

impl<S: 'static> Slider<S> {
    /// `scope` keys the track and prefixes its thumbs' keys; unique in the window.
    pub fn new(scope: &'static str, lens: Lens<S, (), SliderState>) -> Self {
        Slider {
            wiring: Wiring {
                keys: Keys::new(scope),
                lens,
                change: None,
                commit: None,
            },
            size: ThumbSize {
                width: 16.0,
                height: 16.0,
            },
            alignment: ThumbAlignment::Center,
            render: Rc::new(|_, _| el()),
            label: None,
            value_text: None,
        }
    }

    /// The kit's look for one thumb, painting [`ThumbView::disabled`] and
    /// [`ThumbView::active`]. Default: nothing drawn.
    pub fn thumb(mut self, render: impl Fn(&S, &ThumbView) -> El + 'static) -> Self {
        self.render = Rc::new(render);
        self
    }

    /// The box each thumb takes input in, centered on its value. Default: 16 × 16 points.
    pub fn thumb_size(mut self, size: ThumbSize) -> Self {
        self.size = size;
        self
    }

    /// Where each thumb sits at the ends of the track. Default: [`ThumbAlignment::Center`].
    ///
    /// With [`ThumbAlignment::Edge`] a thumb's centre travels the track less one thumb's length,
    /// as the thumb size says, and a press on the track maps onto that span, so the value it
    /// gives sits under the pointer, at any scale the track is drawn at. A fill the kit draws to
    /// [`ThumbView::fraction`] of the track then ends under the thumb, up to half a thumb from its
    /// centre, as in vercel. A track no longer than a thumb leaves no room: its thumbs sit half a
    /// thumb in from its start, and a press or a drag on it moves nothing, where vercel maps the
    /// press onto a span of no length or less.
    pub fn thumb_alignment(mut self, alignment: ThumbAlignment) -> Self {
        self.alignment = alignment;
        self
    }

    /// Each thumb's accessible name. A single thumb defaults to the slider's name; a slider
    /// with more thumbs needs one, unique per thumb ("Minimum price").
    pub fn thumb_label(mut self, words: impl Fn(&S, &ThumbView) -> String + 'static) -> Self {
        self.label = Some(Rc::new(words));
        self
    }

    /// The value as assistive technology reads it ("35 percent"). Default: the number with as
    /// many decimals as the grid's `min` and `step` have, so a step of 0.1 reads "0.3".
    pub fn value_text(mut self, words: impl Fn(&S, &ThumbView) -> String + 'static) -> Self {
        self.value_text = Some(Rc::new(words));
        self
    }

    /// Called with every change a user makes, live: each step of a drag, a key, an assistive
    /// technology step, and a cancel putting values back. Not called for
    /// [`Slider::set_values`].
    pub fn on_change(mut self, callback: impl Fn(&mut S, Change, &mut Tx) + 'static) -> Self {
        self.wiring.change = Some(Rc::new(callback));
        self
    }

    /// Called when values a user changed stand: a released drag, a released or blurred
    /// keyboard gesture, or an assistive-technology step that changed them. After that
    /// change's [`Slider::on_change`].
    pub fn on_commit(mut self, callback: impl Fn(&mut S, Change, &mut Tx) + 'static) -> Self {
        self.wiring.commit = Some(Rc::new(callback));
        self
    }

    /// The slider named `name` on `track`, the app's sized element with its look. The adapter
    /// keys it, makes it the named group and places the thumbs on it, as
    /// [`Slider::thumb_alignment`] says: by default each centred on its value, overhanging the
    /// ends by half a thumb. `dir` is the window's layout direction: a horizontal slider runs
    /// right to left in it, a vertical one grows upward in either.
    pub fn view(&self, s: &S, cx: &Cx<S>, name: &str, dir: LayoutDirection, track: El) -> El {
        let keys = self.wiring.keys;
        let (_, state) = (self.wiring.lens.read)(s);
        let [width, height] = cx.layout_size(keys.owner()).unwrap_or([0.0, 0.0]);
        let thumbs = state.model.thumbs();
        let axis = state.model.axis(dir);
        let inset = self.inset(axis);
        let along = match axis {
            Axis::Horizontal(_) => width,
            Axis::Vertical => height,
        };
        // The inset as a share of the track's laid-out length, which a press applies to the
        // track as drawn: half a thumb or more leaves no travel.
        let share = if inset > 0.0 {
            (inset / along).min(0.5)
        } else {
            0.0
        };
        let layout = ThumbLayout {
            name,
            dir,
            layout_size: [width, height],
            thumbs: thumbs.len(),
            inset,
            share,
        };
        let thumbs: Vec<El> = thumbs
            .iter()
            .map(|&thumb| self.thumb_element(s, state, thumb, &layout))
            .collect();
        let drag = self.wiring.clone();
        let lens = self.wiring.lens;
        track
            .key(keys.owner())
            .role("group")
            .label(name)
            .on_drag(move |s: &mut S, d: &mut Drag, tx: &mut Tx| {
                drag.drag(s, Hit::Track, d, tx, (dir, share))
            })
            .touch_drags_at_once()
            .on_drawn_layout_tx(move |s: &mut S, rect, tx: &mut Tx| {
                (lens.split)(s).1.drawn_track = Some(rect);
                tx.live_only();
            })
            .child(
                // Thumbs sit at physical positions, already flipped for right to left: a
                // left-to-right plane keeps Rune from mirroring them a second time.
                el().absolute(0.0, 0.0)
                    .size(width, height)
                    .dir(Direction::Ltr)
                    .children(thumbs),
            )
    }

    /// The app sets every value, one per thumb: snapped, clamped, sorted and spread to the gap.
    /// It ends a drag without restoring or committing, and calls back nothing. An error
    /// changes nothing.
    pub fn set_values(
        &self,
        s: &mut S,
        values: impl IntoIterator<Item = f64>,
    ) -> Result<(), ConfigError> {
        let (_, state) = (self.wiring.lens.split)(s);
        state.model.replace_values(values)?;
        state.capture = None;
        Ok(())
    }

    /// Disables or enables every thumb. Disabling mid-drag puts the values from before the
    /// press back, through [`Slider::on_change`], and commits nothing. Disabling while a
    /// keyboard step is still uncommitted commits it through [`Slider::on_commit`].
    pub fn set_disabled(&self, s: &mut S, disabled: bool, tx: &mut Tx) {
        let (_, state) = (self.wiring.lens.split)(s);
        let out = state.model.set_disabled(disabled);
        if disabled {
            state.capture = None;
        }
        self.wiring.carry(s, out, tx);
    }

    /// How far in from each end of the track a thumb's centre stops: half its length along the
    /// axis with [`ThumbAlignment::Edge`], else nothing.
    fn inset(&self, axis: Axis) -> f32 {
        match (self.alignment, axis) {
            (ThumbAlignment::Center, _) => 0.0,
            (ThumbAlignment::Edge, Axis::Horizontal(_)) => self.size.width / 2.0,
            (ThumbAlignment::Edge, Axis::Vertical) => self.size.height / 2.0,
        }
    }

    fn thumb_element(
        &self,
        s: &S,
        state: &SliderState,
        thumb: Thumb,
        layout: &ThumbLayout<'_>,
    ) -> El {
        let ThumbLayout {
            name,
            dir,
            layout_size: [width, height],
            thumbs: count,
            inset,
            share,
        } = *layout;
        let model = &state.model;
        let view = ThumbView {
            index: thumb.id.index(),
            value: thumb.value,
            min: thumb.min,
            max: thumb.max,
            fraction: thumb.fraction,
            disabled: model.disabled(),
            active: thumb.active,
        };
        let label = match &self.label {
            Some(words) => words(s, &view),
            None => name.to_owned(),
        };
        debug_assert!(
            count == 1 || (self.label.is_some() && !label.is_empty()),
            "a slider with {count} thumbs needs a thumb_label for each"
        );
        let text = match &self.value_text {
            Some(words) => words(s, &view),
            None => format!("{:.*}", model.grid().decimals(), view.value),
        };
        let physical = model.axis(dir).physical(thumb.fraction) as f32;
        let ThumbSize {
            width: w,
            height: h,
        } = self.size;
        let centre = |length: f32| inset + physical * (length - 2.0 * inset).max(0.0);
        let (x, y) = match model.axis(dir) {
            Axis::Horizontal(_) => (centre(width) - w / 2.0, (height - h) / 2.0),
            Axis::Vertical => ((width - w) / 2.0, centre(height) - h / 2.0),
        };
        let id = thumb.id;
        let key = self.wiring.clone();
        let key_up = self.wiring.clone();
        let blur = self.wiring.clone();
        let step = self.wiring.clone();
        let set = self.wiring.clone();
        let drag = self.wiring.clone();
        (self.render)(s, &view)
            .key(self.wiring.keys.thumb(view.index))
            .size(w, h)
            .absolute(x, y)
            .dir(rune_dir(dir))
            .role("slider")
            .orientation(match model.orientation() {
                ui_behaviors::Orientation::Horizontal => rune::Orientation::Horizontal,
                ui_behaviors::Orientation::Vertical => rune::Orientation::Vertical,
            })
            .label(label)
            .range_value(view.value, view.min, view.max)
            .range_step(model.grid().step())
            .a11y_value(text)
            .on_key(keys::shows_ring(
                move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| key.key(s, id, ev, tx, dir),
            ))
            .on_key_up(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| key_up.key_up(s, id, ev, tx))
            .on_focus_change(move |s: &mut S, focused, tx: &mut Tx| {
                if !focused {
                    blur.blur(s, id, tx);
                }
            })
            .on_step(move |s: &mut S, delta, tx: &mut Tx| step.assistive_step(s, id, delta, tx))
            .on_set_value(move |s: &mut S, value, tx: &mut Tx| set.assistive_set(s, id, value, tx))
            .on_drag(move |s: &mut S, d: &mut Drag, tx: &mut Tx| {
                drag.drag(s, Hit::Thumb(id), d, tx, (dir, share))
            })
            .touch_drags_at_once()
            .disabled(view.disabled)
    }
}

impl<S: 'static> Wiring<S> {
    fn key(
        &self,
        s: &mut S,
        thumb: ThumbId,
        ev: &KeyEvent,
        tx: &mut Tx,
        dir: LayoutDirection,
    ) -> bool {
        let Some(press) = keys::press(ev, tx) else {
            return false;
        };
        let out = (self.lens.split)(s).1.model.on_key(thumb, &press, dir);
        self.carry(s, out, tx)
    }

    fn key_up(&self, s: &mut S, thumb: ThumbId, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(release) = keys::release(ev, tx) else {
            return false;
        };
        let out = (self.lens.split)(s).1.model.on_key_up(thumb, &release);
        self.carry(s, out, tx)
    }

    fn blur(&self, s: &mut S, thumb: ThumbId, tx: &mut Tx) {
        let out = (self.lens.split)(s).1.model.on_blur(thumb);
        self.carry(s, out, tx);
    }

    fn assistive_step(&self, s: &mut S, thumb: ThumbId, delta: i32, tx: &mut Tx) {
        if tx.by_keys() {
            return;
        }
        let delta = StepDelta::new(i64::from(delta));
        let out = (self.lens.split)(s).1.model.adjust(thumb, delta);
        self.carry(s, out, tx);
    }

    fn assistive_set(&self, s: &mut S, thumb: ThumbId, value: f64, tx: &mut Tx) {
        let out = (self.lens.split)(s).1.model.set_to(thumb, value);
        self.carry(s, out, tx);
    }

    /// `share` is how far in from each end of the track the thumbs' centres stop, as a share of
    /// its length.
    fn drag(
        &self,
        s: &mut S,
        hit: Hit,
        d: &Drag,
        tx: &mut Tx,
        (dir, share): (LayoutDirection, f32),
    ) {
        let state = (self.lens.split)(s).1;
        match d.phase {
            Phase::Down => {
                let axis = state.model.axis(dir);
                let drawn = state.drawn_track;
                let Some(projection) = drawn.and_then(|t| Projection::new(t, axis, share)) else {
                    return;
                };
                let Some(at) = projection.position(d.window_point()) else {
                    return;
                };
                let press = match hit {
                    Hit::Track => Press::Track,
                    Hit::Thumb(id) => Press::Thumb(id),
                };
                let began = state.model.begin_drag(press, at);
                if let Some(drag) = began.drag {
                    state.capture = Some(Capture {
                        drag,
                        hit,
                        projection,
                    });
                }
                self.carry(s, began.outcome, tx);
            }
            Phase::Move => {
                let Some(capture) = state.capture.filter(|c| c.hit == hit) else {
                    return;
                };
                if let Some(at) = capture.projection.position(d.window_point()) {
                    let out = state.model.drag_to(capture.drag, at);
                    self.carry(s, out, tx);
                }
            }
            Phase::Up => {
                let Some(capture) = state.capture.filter(|c| c.hit == hit) else {
                    return;
                };
                state.capture = None;
                if d.cancelled() {
                    let out = state.model.end_drag(capture.drag, DragEnd::Cancel);
                    self.carry(s, out, tx);
                } else {
                    self.release(s, capture, d.window_point(), tx);
                }
            }
        }
    }

    fn release(&self, s: &mut S, capture: Capture, point: [f32; 2], tx: &mut Tx) {
        if let Some(at) = capture.projection.position(point) {
            let out = (self.lens.split)(s).1.model.drag_to(capture.drag, at);
            self.carry(s, out, tx);
        }
        let out = (self.lens.split)(s)
            .1
            .model
            .end_drag(capture.drag, DragEnd::Commit);
        self.carry(s, out, tx);
    }

    fn carry(&self, s: &mut S, out: Outcome, tx: &mut Tx) -> bool {
        if out.changed.is_some() {
            tx.instant();
        }
        if let Some(thumb) = out.focus {
            tx.focus(self.keys.thumb(thumb.index()), false);
        }
        if let (Some(callback), Some(change)) = (&self.change, out.changed) {
            callback(s, change, tx);
        }
        if let (Some(callback), Some(change)) = (&self.commit, out.committed) {
            callback(s, change, tx);
        }
        out.handled
    }
}
