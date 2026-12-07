use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

use rune::{Cx, Drag, El, KeyEvent, Phase, Tx, el};
use ui_behaviors::area::{Change, Reason};
use ui_behaviors::drag::DragId;
use ui_behaviors::number::Grid;
use ui_behaviors::{Area as Model, LayoutDirection, Point, Rect};

use crate::js;
use crate::keys::{self, Keys, rune_dir};
use crate::lens::Lens;
use crate::slider::ThumbSize;

/// An area's state for the app to store. It holds the [`ui_behaviors::Area`] and the drag a
/// pointer holds. The app holds the value itself. Disable the area with [`Area::set_disabled`],
/// which also ends a drag, so the model is read-only from here. An `AreaState` is `Send` and
/// `Sync`.
pub struct AreaState {
    model: Model,
    capture: Option<Capture>,
    /// How many times [`Area::view`] has run.
    views: AtomicUsize,
}

impl AreaState {
    /// Wraps `model`, with no drag.
    pub fn new(model: Model) -> Self {
        AreaState {
            model,
            capture: None,
            views: AtomicUsize::new(0),
        }
    }

    /// The model, read-only.
    pub fn model(&self) -> &Model {
        &self.model
    }

    /// Every key, press and move from now on uses these axes, as
    /// [`ui_behaviors::Area::set_axes`]. A drag keeps going.
    pub fn set_axes(&mut self, x: Grid, y: Grid) {
        self.model.set_axes(x, y);
    }
}

/// The thumb, for the kit's renderer and the app's words. The kit returns the thumb's look,
/// and the adapter adds key, size, place, role, name, range, value text and every handler.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct AreaThumbView {
    /// The value the app holds.
    pub value: Point,
    /// Where the value sits on each axis from 0 at `min` to 1 at `max`, with y from the bottom,
    /// as vercel's `--area-x` and `--area-y`. A gradient or a crosshair reads them.
    pub fractions: Point,
    /// The area takes no press, key or step.
    pub disabled: bool,
    /// A pointer drags it.
    pub dragging: bool,
}

type Render<S> = Rc<dyn Fn(&S, &AreaThumbView) -> El>;
type Words<S> = Rc<dyn Fn(&S, &AreaThumbView) -> String>;
type Value<S> = Rc<dyn Fn(&S) -> Point>;
type OnChange<S> = Rc<dyn Fn(&mut S, Change, &mut Tx) -> bool>;
type OnCommit<S> = Rc<dyn Fn(&mut S, Change, &mut Tx)>;

/// A value in two dimensions picked on a surface the app draws, as a color's saturation and
/// brightness, over the app's [`AreaState`] in its root state `S`. The app holds the value, which
/// the area reads with the function given to [`Area::new`]. A cheap descriptor. Build it where
/// needed, in `view` and in a handler that sets the value.
///
/// The thumb is a `slider` for the x axis, named by the app, as in vercel. Its number is x,
/// between x's bounds, and its value text names both axes, "X 30%, Y 80%" with the labels of
/// [`Area::axis_labels`] in place of "X" and "Y", or the words of [`Area::value_text`]. It is a
/// Tab stop with real focus. `ui-behaviors` owns its keys ([`ui_behaviors::area`]). The arrows
/// step an axis by its step, and Shift with an arrow by ten steps. Right to left, Left and Right
/// swap. Page Up and Page Down step y by a tenth of its range, and Home and End take x to its
/// ends. A key with Alt, ⌘ or Control goes on to the app. Assistive technology's Increment and
/// Decrement step x by its step, the number the thumb reads, as the APG's slider steps its value.
/// The thumb offers no Set Value, since vercel's thumb has none and the value has two numbers.
///
/// A press on the surface or the thumb jumps the value to the point under the pointer, with x
/// from the surface's left edge, or from its right edge right to left, and y from its bottom
/// edge. It focuses the thumb without the ring. A drag follows the pointer past the edges, held
/// to each axis's bounds, and each move is a change of its own. The release commits the value
/// the app holds, with the reason that changed it last, even when the press changed nothing.
/// Escape, a window blur, a modal opening and the surface leaving the view end the drag the same
/// way, since Rune ends it with a cancelled release. A press while a drag is open, as Rune sends
/// for a mouse whose release it lost, commits that drag with the value the app holds and starts
/// another. Touch drags at once.
///
/// Two clear elements the adapter lays over the surface and the thumb take every press and move.
/// One covers the surface, above all the app puts on it, so every press on the surface is the
/// area's. The other lies under it and covers the box the view puts the thumb in, grown to whole
/// points, so it takes a press where the thumb overhangs the edges. Neither glides in a commit
/// that animates. Rune hands each the pointer from its top left where Rune draws it at the
/// sample, after scrolling, live offsets and the surface's scale, and the adapter adds where it
/// put the element on the surface. So each sample reads the pointer's place on the surface as
/// drawn then, whatever the kit's look does to the thumb under it, such as a scale or a glide to
/// a value the app set. The surface's size is the size Rune laid it out at, which Rune hands the
/// view again in the commit that resizes it. Vercel reads the surface's rect at each sample too.
/// Hover passes through both elements, and a press on them leaves focus alone until the adapter
/// focuses the thumb, as vercel's press prevents the browser's own focus change.
///
/// [`Area::on_change`] takes or refuses each change. [`Area::on_commit`] hears the end of each
/// press, and each key or assistive step whose change the app took, with the value the app then
/// holds, as vercel's `onCommit`.
///
/// A disabled area reads as disabled and leaves the Tab order, as vercel's thumb takes
/// `aria-disabled` and `tabindex="-1"`. Its thumb keeps the focus it holds, and a press on the
/// thumb focuses it. It takes no key, step, press or drag, so its keys go on to the app and the
/// page. [`Area::set_disabled`] during a drag ends the drag and commits it, as vercel's does.
///
/// The thumb sits on the surface centered on the value's place, which Rune doesn't mirror right
/// to left, and overhangs the edges by half its size. It is [`Area::thumb_size`] whatever the
/// surface's size, so a small surface keeps a thumb to press. The surface's element key is the
/// scope, and the thumb's is `scope/thumb`.
///
/// The surface takes `key`, the thumb as a child, and while enabled the two clear elements as
/// children, keyed `scope/grip` and `scope/press`. They take their size and absolute place,
/// `unmirrored`, `a11y_hidden`, `hover_passes_below`, `preserve_focus_on_press`,
/// `instant_changes`, `on_drag` and touch drags at once. The thumb takes `key`, its size and
/// absolute place, `unmirrored`, `dir`, `role`, `label`, `range_value`, `a11y_value`, `on_key`,
/// `on_step` and `on_focus_change`, and while disabled `aria_disabled` and `tab_index(-1)`. The
/// kit's look sets none of those.
///
/// Every handler costs O(1), and so does a view. An [`Area`] holds the app's functions in `Rc`,
/// so it is neither `Send` nor `Sync`.
///
/// Where this differs from vercel:
///
/// - Rune has no role description, so the thumb reads as a slider, without vercel's "2D slider".
/// - The adapter places the thumb with its absolute place. Vercel's `thumbStyle` writes
///   `inset-inline-start` and `top` percentages and `--area-x` and `--area-y`, which the kit reads
///   as [`AreaThumbView::fractions`].
/// - A press on the kit's look outside the surface and beyond the thumb's box, as on a look drawn
///   larger than its box, only focuses the thumb. Vercel's area takes it, since the browser finds
///   the thumb where it draws it.
/// - Escape, a window blur, a modal opening and the surface leaving the view end a drag and commit
///   it. Vercel's drag keeps going through Escape and a window blur.
/// - A touch takes the pointer from a mouse drag still open, as Rune hands it to the touch. Rune
///   first moves the mouse drag to where the touch lands, in the frame of the touch's press, and
///   sends the mouse drag nothing more. So a press on the area at the window point and in the
///   frame of the drag's last move puts that move back: [`Area::on_change`] hears the value from
///   before it, with [`Reason::Drag`], the mouse drag commits there, and the touch's press then
///   jumps the value under the touch. When the touch lands elsewhere and focus leaves the thumb in
///   that frame, the move goes back the same way and the mouse drag commits where the mouse left
///   it. A press elsewhere that keeps focus where it is leaves the mouse drag open at the move
///   until the next press on the area commits it. Vercel refuses the touch and keeps the mouse
///   drag to its release.
/// - A second mouse press with no release between, as Rune sends for a mouse whose release it
///   lost, where the mouse moved in the same frame, puts that move back too, since Rune hands the
///   adapter the same move and press as for a touch that takes over. So the drag commits where the
///   mouse was before the move, and the press then jumps the value to where the mouse is. Vercel's
///   drag keeps each move it took.
/// - Assistive technology's Increment and Decrement step x. Vercel's area has no handler of its
///   own for them.
pub struct Area<S> {
    wiring: Wiring<S>,
    size: ThumbSize,
    render: Render<S>,
    labels: [String; 2],
    value_text: Option<Words<S>>,
}

struct Wiring<S> {
    keys: Keys,
    lens: Lens<S, (), AreaState>,
    value: Value<S>,
    change: Option<OnChange<S>>,
    commit: Option<OnCommit<S>>,
}

impl<S> Clone for Wiring<S> {
    fn clone(&self) -> Self {
        Wiring {
            keys: self.keys,
            lens: self.lens,
            value: self.value.clone(),
            change: self.change.clone(),
            commit: self.commit.clone(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Hit {
    Surface,
    Thumb,
}

#[derive(Clone, Copy, Debug)]
struct Place {
    hit: Hit,
    /// Where the element's top left sits on the surface, in the surface's points.
    offset: [f32; 2],
    /// The element's size.
    size: [f32; 2],
    /// The surface's laid out size.
    surface: [f32; 2],
}

impl Place {
    /// The smallest box on whole points that holds this one. Rune draws an element at a fraction
    /// of a point on its own fine grid, so the pointer it hands one reads a little off the surface.
    fn whole_points(self) -> Place {
        let [x, y] = self.offset.map(f32::floor);
        let [right, bottom] = [self.offset[0] + self.size[0], self.offset[1] + self.size[1]];
        Place {
            offset: [x, y],
            size: [right.ceil() - x, bottom.ceil() - y],
            ..self
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Capture {
    drag: DragId,
    hit: Hit,
    moved: Option<Moved>,
}

/// The capture's last move. Rune moves a drag still open to where a press elsewhere lands, in
/// that press's frame, and sends the drag nothing more.
#[derive(Clone, Copy, Debug)]
struct Moved {
    /// The pointer's place in the window.
    at: [f32; 2],
    clock: f64,
    /// [`AreaState::views`] at the move.
    views: usize,
    /// The value before the move, when the app took the move's change.
    from: Option<Point>,
}

impl<S: 'static> Area<S> {
    /// `scope` keys the surface and prefixes the thumb's key, unique in the window. `value` reads
    /// the value the app holds, such as `|s| s.mix`, or one made from other state. A debug build
    /// panics on a scope that holds a `/` or ends in `-popup`, `-start`, `-end` or `-tooltip`.
    pub fn new(
        scope: &'static str,
        lens: Lens<S, (), AreaState>,
        value: impl Fn(&S) -> Point + 'static,
    ) -> Self {
        Area {
            wiring: Wiring {
                keys: Keys::new(scope),
                lens,
                value: Rc::new(value),
                change: None,
                commit: None,
            },
            size: ThumbSize::new(16.0, 16.0).expect("16 by 16 points is a thumb size"),
            render: Rc::new(|_, _| el()),
            labels: [String::from("X"), String::from("Y")],
            value_text: None,
        }
    }

    /// The kit's look for the thumb, painting [`AreaThumbView::disabled`] and
    /// [`AreaThumbView::dragging`]. Nothing is drawn by default.
    pub fn thumb(mut self, render: impl Fn(&S, &AreaThumbView) -> El + 'static) -> Self {
        self.render = Rc::new(render);
        self
    }

    /// The box the thumb takes input in, centered on the value. 16 × 16 points by default.
    pub fn thumb_size(mut self, size: ThumbSize) -> Self {
        self.size = size;
        self
    }

    /// The names of the x and y axes in the default value text, as vercel's axis `label`.
    /// "X" and "Y" by default.
    pub fn axis_labels(mut self, x: impl Into<String>, y: impl Into<String>) -> Self {
        self.labels = [x.into(), y.into()];
        self
    }

    /// The value as assistive technology reads it ("60% saturation, 80% brightness"), as
    /// vercel's `valueText`. By default each axis's label and its percentage, rounded as
    /// JavaScript's `Math.round` rounds it, as in "X 30%, Y 80%".
    pub fn value_text(mut self, words: impl Fn(&S, &AreaThumbView) -> String + 'static) -> Self {
        self.value_text = Some(Rc::new(words));
        self
    }

    /// Called with each change a user makes, live, and with [`Area::set`]'s. The app sets the
    /// value and returns `true`, or keeps it and returns `false`, as vercel's `set`. Without it,
    /// nothing changes.
    ///
    /// When a touch takes the pointer from a mouse drag, on the area or elsewhere, it hears the
    /// point Rune moved the drag to and then the value from before that move, with
    /// [`Reason::Drag`], in one frame, as it does for a second mouse press with no release between
    /// where the mouse moved in that frame. Rune draws no frame between the two, and no commit
    /// carries the first unless the app refuses the second.
    pub fn on_change(
        mut self,
        callback: impl Fn(&mut S, Change, &mut Tx) -> bool + 'static,
    ) -> Self {
        self.wiring.change = Some(Rc::new(callback));
        self
    }

    /// Called with the value the app holds when a press ends, released or cancelled, and after
    /// a key or assistive step whose change the app took, with the reason that changed it last.
    pub fn on_commit(mut self, callback: impl Fn(&mut S, Change, &mut Tx) + 'static) -> Self {
        self.wiring.commit = Some(Rc::new(callback));
        self
    }

    /// The area whose thumb is named `name`, on `surface`, the app's sized element with its look.
    /// The adapter keys the surface and places the thumb on it. `dir` is the window's layout
    /// direction, in which x runs from the surface's right edge right to left.
    pub fn view(&self, s: &S, cx: &Cx<S>, name: &str, dir: LayoutDirection, surface: El) -> El {
        let keys = self.wiring.keys;
        let (_, state) = (self.wiring.lens.read)(s);
        state.views.fetch_add(1, Ordering::Relaxed);
        let value = (self.wiring.value)(s);
        let view = AreaThumbView {
            value,
            fractions: state.model.fractions(value),
            disabled: state.model.disabled(),
            dragging: state.capture.is_some(),
        };
        let size = cx.layout_size(keys.owner()).unwrap_or([0.0, 0.0]);
        let thumb = self.thumb_place(&view, dir, size);
        let surface = surface.key(keys.owner()).child(self.thumb_element(
            s,
            state,
            &view,
            name,
            dir,
            thumb.offset,
        ));
        if view.disabled {
            return surface;
        }
        let whole = Place {
            hit: Hit::Surface,
            offset: [0.0, 0.0],
            size,
            surface: size,
        };
        surface
            .child(self.catcher("grip", thumb.whole_points(), dir))
            .child(self.catcher("press", whole, dir))
    }

    /// The app sets the value to `to`, landed on each axis's grid, through [`Area::on_change`]
    /// with [`ui_behaviors::area::Reason::Imperative`]. It works while disabled too, and commits
    /// nothing, as vercel's `set`. Whether the app took a change.
    pub fn set(&self, s: &mut S, to: Point, tx: &mut Tx) -> bool {
        let value = (self.wiring.value)(s);
        match (self.wiring.lens.read)(s).1.model.set(value, to) {
            Some(change) => self.wiring.change(s, change, tx),
            None => false,
        }
    }

    /// Disables or enables the area. Disabling it during a drag ends the drag, which commits the
    /// value the app holds through [`Area::on_commit`]. Disabling it from [`Area::on_change`]
    /// while the app takes a drag's change commits the reason from before that change, as
    /// [`ui_behaviors::area`] says.
    pub fn set_disabled(&self, s: &mut S, disabled: bool, tx: &mut Tx) {
        let value = (self.wiring.value)(s);
        let (_, state) = (self.wiring.lens.split)(s);
        let commit = state.model.set_disabled(disabled, value);
        if disabled {
            state.capture = None;
        }
        if let Some(commit) = commit {
            self.wiring.commit(s, commit, tx);
        }
    }

    fn thumb_place(&self, view: &AreaThumbView, dir: LayoutDirection, surface: [f32; 2]) -> Place {
        let across = match dir {
            LayoutDirection::LeftToRight => view.fractions.x,
            LayoutDirection::RightToLeft => 1.0 - view.fractions.x,
        };
        let [width, height] = surface;
        let [w, h] = self.size.points();
        Place {
            hit: Hit::Thumb,
            offset: [
                across as f32 * width - w / 2.0,
                (1.0 - view.fractions.y) as f32 * height - h / 2.0,
            ],
            size: [w, h],
            surface,
        }
    }

    fn thumb_element(
        &self,
        s: &S,
        state: &AreaState,
        view: &AreaThumbView,
        name: &str,
        dir: LayoutDirection,
        [left, top]: [f32; 2],
    ) -> El {
        let model = &state.model;
        let text = match &self.value_text {
            Some(words) => words(s, view),
            None => {
                let percents = model.percents(view.value);
                let [x, y] = &self.labels;
                let (px, py) = (js::number(percents.x), js::number(percents.y));
                format!("{x} {px}%, {y} {py}%")
            }
        };
        let [w, h] = self.size.points();
        let key = self.wiring.clone();
        let step = self.wiring.clone();
        let blur = self.wiring.clone();
        let thumb = (self.render)(s, view)
            .key(self.wiring.keys.part("thumb"))
            .size(w, h)
            .absolute(left, top)
            .unmirrored()
            .dir(rune_dir(dir))
            .role("slider")
            .label(name)
            .range_value(view.value.x, model.x().min(), model.x().max())
            .a11y_value(text)
            .on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| key.key(s, ev, tx, dir))
            .on_step(move |s: &mut S, delta, tx: &mut Tx| step.assistive_step(s, delta, tx))
            .on_focus_change(move |s: &mut S, focused, tx: &mut Tx| {
                if !focused {
                    blur.blur(s, tx);
                }
            });
        match view.disabled {
            true => thumb.aria_disabled(true).tab_index(-1),
            false => thumb,
        }
    }

    fn catcher(&self, part: &str, place: Place, dir: LayoutDirection) -> El {
        let [x, y] = place.offset;
        let [w, h] = place.size;
        let drag = self.wiring.clone();
        el().key(self.wiring.keys.part(part))
            .size(w, h)
            .absolute(x, y)
            .unmirrored()
            .a11y_hidden()
            .hover_passes_below()
            .preserve_focus_on_press(true)
            .instant_changes()
            .touch_drags_at_once()
            .on_drag(move |s: &mut S, d: &mut Drag, tx: &mut Tx| drag.drag(s, place, d, tx, dir))
    }
}

impl<S: 'static> Wiring<S> {
    fn key(&self, s: &mut S, ev: &KeyEvent, tx: &mut Tx, dir: LayoutDirection) -> bool {
        let Some(press) = keys::press(ev, tx) else {
            return false;
        };
        let value = (self.value)(s);
        let out = (self.lens.read)(s).1.model.on_key(value, &press, dir);
        if let Some(change) = out.change {
            self.step(s, change, tx);
        }
        out.handled
    }

    fn assistive_step(&self, s: &mut S, delta: i32, tx: &mut Tx) {
        if tx.by_keys() {
            return;
        }
        let value = (self.value)(s);
        if let Some(change) = (self.lens.read)(s).1.model.adjust(value, delta) {
            self.step(s, change, tx);
        }
    }

    fn step(&self, s: &mut S, change: Change, tx: &mut Tx) {
        if self.change(s, change, tx) {
            let value = (self.value)(s);
            self.commit(
                s,
                Change {
                    value,
                    reason: change.reason,
                },
                tx,
            );
        }
    }

    fn drag(&self, s: &mut S, place: Place, d: &Drag, tx: &mut Tx, dir: LayoutDirection) {
        let [left, top] = place.offset;
        let at = Point::new(
            f64::from(left) + f64::from(d.x),
            f64::from(top) + f64::from(d.y),
        );
        let [width, height] = place.surface;
        let surface = Rect::new(0.0, 0.0, f64::from(width), f64::from(height));
        let window = d.window_point();
        match d.phase {
            Phase::Down => {
                self.put_back_a_takeover_move(s, window, tx);
                let value = (self.value)(s);
                let (_, state) = (self.lens.split)(s);
                let Some(pressed) = state.model.press(value, at, surface, dir) else {
                    return;
                };
                state.capture = Some(Capture {
                    drag: pressed.drag,
                    hit: place.hit,
                    moved: None,
                });
                if let Some(commit) = pressed.interrupted {
                    self.commit(s, commit, tx);
                }
                if let Some(change) = pressed.change {
                    self.change(s, change, tx);
                }
                tx.focus(self.keys.part("thumb"), false);
            }
            Phase::Move => {
                let (value, clock) = ((self.value)(s), tx.clock());
                let (_, state) = (self.lens.split)(s);
                let views = state.views.load(Ordering::Relaxed);
                let Some(capture) = state.capture.as_mut().filter(|c| c.hit == place.hit) else {
                    return;
                };
                capture.moved = Some(Moved {
                    at: window,
                    clock,
                    views,
                    from: None,
                });
                let id = capture.drag;
                let Some(change) = state.model.drag_to(id, value, at, surface, dir) else {
                    return;
                };
                if self.change(s, change, tx) {
                    let (_, state) = (self.lens.split)(s);
                    state.model.took(id);
                    if let Some(capture) = state.capture.as_mut().filter(|c| c.drag == id) {
                        capture.moved = Some(Moved {
                            at: window,
                            clock,
                            views,
                            from: Some(value),
                        });
                    }
                }
            }
            Phase::Up => {
                let value = (self.value)(s);
                let (_, state) = (self.lens.split)(s);
                let Some(id) = state.capture.filter(|c| c.hit == place.hit).map(|c| c.drag) else {
                    return;
                };
                state.capture = None;
                if let Some(commit) = state.model.end(id, value) {
                    self.commit(s, commit, tx);
                }
            }
        }
    }

    /// Rune runs a frame's pointer handlers with no view between them. So focus leaving the
    /// thumb in the frame of the capture's last move, with no view since, is the press elsewhere
    /// that Rune moved the drag to, and the move goes back and the drag ends there. A modal the
    /// app opens from the move's change takes focus after the view that draws it, and Rune
    /// cancels the drag in the next frame.
    fn blur(&self, s: &mut S, tx: &mut Tx) {
        let clock = tx.clock();
        let (_, state) = (self.lens.split)(s);
        let views = state.views.load(Ordering::Relaxed);
        let Some((drag, moved)) = state.capture.and_then(|c| {
            c.moved
                .filter(|m| m.clock == clock && m.views == views)
                .map(|m| (c.drag, m))
        }) else {
            return;
        };
        state.capture = None;
        self.put_back(s, moved, tx);
        let value = (self.value)(s);
        if let Some(commit) = (self.lens.split)(s).1.model.end(drag, value) {
            self.commit(s, commit, tx);
        }
    }

    /// Rune moves a mouse drag still open to where a touch lands, then hands the touch's press to
    /// the element under it, in one frame at one window point. A second mouse press with no
    /// release between, where the mouse moved in that frame, reaches the adapter the same way.
    fn put_back_a_takeover_move(&self, s: &mut S, at: [f32; 2], tx: &mut Tx) {
        let clock = tx.clock();
        let moved = (self.lens.read)(s).1.capture.and_then(|c| c.moved);
        if let Some(moved) = moved.filter(|m| m.at == at && m.clock == clock) {
            self.put_back(s, moved, tx);
        }
    }

    fn put_back(&self, s: &mut S, moved: Moved, tx: &mut Tx) {
        if let Some(from) = moved.from.filter(|&from| from != (self.value)(s)) {
            let back = Change {
                value: from,
                reason: Reason::Drag,
            };
            self.change(s, back, tx);
        }
    }

    fn change(&self, s: &mut S, change: Change, tx: &mut Tx) -> bool {
        tx.instant();
        match &self.change {
            Some(callback) => callback(s, change, tx),
            None => false,
        }
    }

    fn commit(&self, s: &mut S, commit: Change, tx: &mut Tx) {
        if let Some(callback) = &self.commit {
            callback(s, commit, tx);
        }
    }
}
