use std::rc::Rc;

use rune::{Cursor, Cx, Drag, El, KeyEvent, Phase, Tx, col, el, row};
use ui_behaviors::splitter::{ConfigError, DragEnd, DragId, HandleId, Outcome, PanelId, Position};
use ui_behaviors::{LayoutDirection, Orientation, Splitter as Model};

use crate::keys::{self, Keys, rune_dir};
use crate::lens::Lens;

const DEFAULT_THICKNESS_POINTS: f32 = 8.0;

/// A splitter's state for the app to store: the [`ui_behaviors::Splitter`] and what the adapter
/// measured and holds for a drag. Change the sizes with [`Splitter::set_layout`], which also ends
/// a drag, so the model is read-only from here.
pub struct SplitterState {
    model: Model,
    drawn_group: Option<[f32; 4]>,
    drawn_handles: Box<[f32]>,
    capture: Option<Capture>,
}

impl SplitterState {
    /// Wraps `model`, with nothing measured and no drag.
    pub fn new(model: Model) -> Self {
        SplitterState {
            drawn_handles: vec![0.0; model.panels().len() - 1].into(),
            model,
            drawn_group: None,
            capture: None,
        }
    }

    /// The model, read-only. Change the sizes with [`Splitter::set_layout`].
    pub fn model(&self) -> &Model {
        &self.model
    }

    fn drop_capture_unless_dragging(&mut self) {
        if !self.model.dragging() {
            self.capture = None;
        }
    }
}

/// One handle, for the kit's renderer and the app's words. The kit returns the handle's look,
/// with its thickness along the group. The adapter then adds key, role, name, range, value
/// text and every handler, and stretches it across the group.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct HandleView {
    /// Its place. Handle `i` sits between panels `i` and `i + 1`.
    pub index: usize,
    /// The size of the panel before it, in percent.
    pub value: f64,
    /// The smallest the panel before it can get from here, in percent.
    pub min: f64,
    /// The largest the panel before it can get from here, in percent.
    pub max: f64,
    /// Which way the panels are laid out. The handle runs across it.
    pub orientation: Orientation,
    /// The splitter is disabled, so every handle is.
    pub disabled: bool,
    /// A pointer drags it.
    pub active: bool,
}

type Render<S> = Rc<dyn Fn(&S, &HandleView) -> El>;
type Words<S> = Rc<dyn Fn(&S, &HandleView) -> String>;
type Callback<S> = Rc<dyn Fn(&mut S, &[f64], &mut Tx)>;

/// A splitter over the app's [`SplitterState`] in its root state `S`. It lays the app's panels
/// out in a row or a column, with a handle between each two. It is a cheap descriptor, so build
/// it where needed, in `view` and in a handler that sets the sizes.
///
/// Each handle is a focusable separator, which assistive technology reads as a splitter. Its
/// value is the size of the panel before it, which it controls, in percent of the length the
/// panels share. Every handle is a Tab stop. `ui-behaviors` owns every key through handlers on
/// each handle: the arrows along the group by the step, Shift with an arrow by the large step,
/// Home and End to the handle's range, and Enter to collapse and restore. Keys with Alt, the
/// primary or the secondary modifier reach the app. Rune's step handler carries assistive
/// technology's Increment and Decrement, and a value it sets lands where a drag to that size
/// would. That handler also takes the arrows across the group and Page Up and Page Down from
/// the keyboard, so they do nothing and reach no one.
///
/// A press on a handle drags it and takes no focus. A double-click on a handle beside a
/// collapsible panel collapses and restores it as Enter does, and on any other handle puts the
/// handle back where the layout started ([`ui_behaviors::Splitter::double_click`]). Escape, a
/// window blur, a modal opening or the splitter leaving the view cancels a drag back to the
/// sizes from before the press. Touch drags at once.
///
/// [`Splitter::on_change`] hears every change live. [`Splitter::on_commit`] hears a released
/// drag that changed the sizes, a keyboard gesture that changed them when a release, a blur,
/// or a press on a handle ends it, a collapse or restore, and every assistive-technology step
/// that changed them.
pub struct Splitter<S> {
    wiring: Wiring<S>,
    render: Render<S>,
    label: Words<S>,
    value_text: Option<Words<S>>,
}

struct Wiring<S> {
    keys: Keys,
    lens: Lens<S, (), SplitterState>,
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
    vertical: bool,
    signed_percent_per_point: f64,
}

impl Projection {
    fn new(state: &SplitterState, dir: LayoutDirection) -> Option<Self> {
        let vertical = state.model.orientation() == Orientation::Vertical;
        let group = state.drawn_group?;
        let length = if vertical { group[3] } else { group[2] };
        let shared = f64::from(length - state.drawn_handles.iter().sum::<f32>());
        let reversed = !vertical && dir == LayoutDirection::RightToLeft;
        let sign = if reversed { -1.0 } else { 1.0 };
        (shared.is_finite() && shared > 0.0).then_some(Projection {
            vertical,
            signed_percent_per_point: sign * 100.0 / shared,
        })
    }

    fn position(self, [x, y]: [f32; 2]) -> Option<Position> {
        let along = if self.vertical { y } else { x };
        Position::new(f64::from(along) * self.signed_percent_per_point)
    }
}

#[derive(Clone, Copy, Debug)]
struct Capture {
    drag: DragId,
    handle: HandleId,
    projection: Projection,
}

impl<S: 'static> Splitter<S> {
    /// `scope` keys the group and prefixes its panels' and handles' keys. It must be unique in
    /// the window. Panel `i` is keyed `{scope}/panel/{i}` and handle `i` `{scope}/handle/{i}`.
    pub fn new(scope: &'static str, lens: Lens<S, (), SplitterState>) -> Self {
        Splitter {
            wiring: Wiring {
                keys: Keys::new(scope),
                lens,
                change: None,
                commit: None,
            },
            render: Rc::new(|_, handle| match handle.orientation {
                Orientation::Horizontal => el().w(DEFAULT_THICKNESS_POINTS),
                Orientation::Vertical => el().h(DEFAULT_THICKNESS_POINTS),
            }),
            label: Rc::new(|_, handle| format!("Resize panel {}", handle.index + 1)),
            value_text: None,
        }
    }

    /// The kit's look for one handle, with its thickness along the group, painting
    /// [`HandleView::disabled`] and [`HandleView::active`]. Default: nothing drawn, 8 points
    /// thick.
    pub fn handle(mut self, render: impl Fn(&S, &HandleView) -> El + 'static) -> Self {
        self.render = Rc::new(render);
        self
    }

    /// Each handle's accessible name, such as "Resize sidebar". Default: "Resize panel 1" for
    /// the handle after the first panel, and so on.
    pub fn handle_label(mut self, words: impl Fn(&S, &HandleView) -> String + 'static) -> Self {
        self.label = Rc::new(words);
        self
    }

    /// The value as assistive technology reads it ("30 percent"). Default: the size in whole
    /// percent, "30".
    pub fn value_text(mut self, words: impl Fn(&S, &HandleView) -> String + 'static) -> Self {
        self.value_text = Some(Rc::new(words));
        self
    }

    /// Called with every panel's size on every change a user makes, live: each move of a drag,
    /// a key, a collapse or restore, an assistive-technology step, and a cancel putting the
    /// sizes back. Not called for [`Splitter::set_layout`].
    pub fn on_change(mut self, callback: impl Fn(&mut S, &[f64], &mut Tx) + 'static) -> Self {
        self.wiring.change = Some(Rc::new(callback));
        self
    }

    /// Called with every panel's size when sizes a user changed stand: a released drag, a
    /// keyboard gesture that a release, a blur, or a press on a handle ends, a collapse or
    /// restore, or an assistive-technology step. After that change's [`Splitter::on_change`].
    pub fn on_commit(mut self, callback: impl Fn(&mut S, &[f64], &mut Tx) + 'static) -> Self {
        self.wiring.commit = Some(Rc::new(callback));
        self
    }

    /// The group, which holds the app's `panels` in a row or a column, as the model's
    /// orientation says, with a handle between each two. `panels` has one element per panel in
    /// the model, in order. The adapter puts each panel's element in a keyed element of its
    /// own, sized along the group by the panel's share. The panel's element fills that length,
    /// and across the group it stretches unless it sets its own size. Size the returned group,
    /// and leave each panel's size along the group to the adapter. The content of a panel
    /// collapsed to zero is inert and out of the accessibility tree, as no one can see it. Its
    /// keyed element stays in the tree, so the handle before it still names the panel it
    /// controls. Clip a panel's content when it can overflow. `dir` is the window's layout
    /// direction. Right to left, a horizontal group starts at the right.
    pub fn view(&self, s: &S, _cx: &Cx<S>, dir: LayoutDirection, panels: Vec<El>) -> El {
        let keys = self.wiring.keys;
        let (_, state) = (self.wiring.lens.read)(s);
        let model = &state.model;
        debug_assert_eq!(
            panels.len(),
            model.panels().len(),
            "a splitter needs one element per panel"
        );
        let handles = model.handles();
        let along = || match model.orientation() {
            Orientation::Horizontal => row(),
            Orientation::Vertical => col(),
        };
        let lens = self.wiring.lens;
        let mut group = along()
            .key(keys.owner())
            .dir(rune_dir(dir))
            .on_drawn_layout_tx(move |s: &mut S, rect, tx: &mut Tx| {
                (lens.split)(s).1.drawn_group = Some(rect);
                tx.live_only();
            });
        for (i, content) in panels.into_iter().enumerate() {
            let id = PanelId::new(i);
            let mut content = content.grow(1.0).min_w(0.0).min_h(0.0).self_stretch();
            if model.is_collapsed(id) && model.panels()[i].collapsed_size() == Some(0.0) {
                content = content.inert().a11y_hidden();
            }
            let panel = along()
                .key(keys.panel(&i))
                .grow(model.sizes()[i] as f32)
                .min_w(0.0)
                .min_h(0.0)
                .self_stretch()
                .child(content);
            group = group.child(panel);
            if let Some(&handle) = handles.get(i) {
                group = group.child(self.handle_element(s, state, handle, dir));
            }
        }
        group
    }

    /// The app sets every size, one per panel, fitted to the panels' bounds. It ends a drag
    /// without restoring or committing, and calls back nothing. An error changes nothing.
    pub fn set_layout(
        &self,
        s: &mut S,
        sizes: impl IntoIterator<Item = f64>,
    ) -> Result<(), ConfigError> {
        let (_, state) = (self.wiring.lens.split)(s);
        state.model.set_layout(sizes)?;
        state.drop_capture_unless_dragging();
        Ok(())
    }

    /// The app collapses `panel`, as Enter on its handle does, through [`Splitter::on_change`]
    /// and [`Splitter::on_commit`]. It ends a drag without restoring it. A panel the model
    /// doesn't have changes nothing and leaves a drag going.
    pub fn collapse(&self, s: &mut S, panel: PanelId, tx: &mut Tx) {
        let out = (self.wiring.lens.split)(s).1.model.collapse(panel);
        self.wiring.carry(s, out, tx);
    }

    /// The app restores a collapsed `panel` to the size it had, as [`Splitter::collapse`]
    /// collapses it.
    pub fn expand(&self, s: &mut S, panel: PanelId, tx: &mut Tx) {
        let out = (self.wiring.lens.split)(s).1.model.expand(panel);
        self.wiring.carry(s, out, tx);
    }

    /// Disables or enables every handle. Disabling mid-drag ends the drag with its sizes and
    /// commits them through [`Splitter::on_commit`], as it does keys held on a handle.
    pub fn set_disabled(&self, s: &mut S, disabled: bool, tx: &mut Tx) {
        let out = (self.wiring.lens.split)(s).1.model.set_disabled(disabled);
        self.wiring.carry(s, out, tx);
    }

    fn handle_element(
        &self,
        s: &S,
        state: &SplitterState,
        handle: ui_behaviors::splitter::Handle,
        dir: LayoutDirection,
    ) -> El {
        let model = &state.model;
        let orientation = model.orientation();
        let view = HandleView {
            index: handle.id.index(),
            value: handle.value,
            min: handle.min,
            max: handle.max,
            orientation,
            disabled: model.disabled(),
            active: handle.active,
        };
        let text = match &self.value_text {
            Some(words) => words(s, &view),
            None => format!("{:.0}", view.value),
        };
        let id = handle.id;
        let keys = self.wiring.keys;
        let measure = self.wiring.lens;
        let key = self.wiring.clone();
        let key_up = self.wiring.clone();
        let blur = self.wiring.clone();
        let step = self.wiring.clone();
        let set = self.wiring.clone();
        let drag = self.wiring.clone();
        let double_click = self.wiring.clone();
        let (across, cursor) = match orientation {
            Orientation::Horizontal => (rune::Orientation::Vertical, Cursor::ResizeEw),
            Orientation::Vertical => (rune::Orientation::Horizontal, Cursor::ResizeNs),
        };
        (self.render)(s, &view)
            .key(keys.part(&format!("handle/{}", view.index)))
            .self_stretch()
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
            .on_drag(move |s: &mut S, d: &mut Drag, tx: &mut Tx| drag.drag(s, id, d, tx, dir))
            .on_double_press(move |s: &mut S, tx: &mut Tx| double_click.double_click(s, id, tx))
            .on_drawn_layout_tx(move |s: &mut S, [_, _, w, h], tx: &mut Tx| {
                let state = (measure.split)(s).1;
                state.drawn_handles[id.index()] = match state.model.orientation() {
                    Orientation::Horizontal => w,
                    Orientation::Vertical => h,
                };
                tx.live_only();
            })
            .touch_drags_at_once()
            .preserve_focus_on_press(true)
            .cursor(cursor)
            .role("separator")
            .orientation(across)
            .label((self.label)(s, &view))
            .controls(keys.panel(&view.index))
            .range_value(view.value, view.min, view.max)
            .range_step(model.step())
            .a11y_value(text)
            .disabled(view.disabled)
    }
}

impl<S: 'static> Wiring<S> {
    fn key(
        &self,
        s: &mut S,
        handle: HandleId,
        ev: &KeyEvent,
        tx: &mut Tx,
        dir: LayoutDirection,
    ) -> bool {
        let Some(press) = keys::press(ev, tx) else {
            return false;
        };
        let out = (self.lens.split)(s).1.model.on_key(handle, &press, dir);
        self.carry(s, out, tx)
    }

    fn key_up(&self, s: &mut S, handle: HandleId, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(release) = keys::release(ev, tx) else {
            return false;
        };
        let out = (self.lens.split)(s).1.model.on_key_up(handle, &release);
        self.carry(s, out, tx)
    }

    fn blur(&self, s: &mut S, handle: HandleId, tx: &mut Tx) {
        let out = (self.lens.split)(s).1.model.on_blur(handle);
        self.carry(s, out, tx);
    }

    fn assistive_step(&self, s: &mut S, handle: HandleId, delta: i32, tx: &mut Tx) {
        if tx.by_keys() {
            return;
        }
        let out = (self.lens.split)(s).1.model.adjust(handle, delta);
        self.carry(s, out, tx);
    }

    fn assistive_set(&self, s: &mut S, handle: HandleId, value: f64, tx: &mut Tx) {
        let out = (self.lens.split)(s).1.model.set_size(handle, value);
        self.carry(s, out, tx);
    }

    fn double_click(&self, s: &mut S, handle: HandleId, tx: &mut Tx) {
        let out = (self.lens.split)(s).1.model.double_click(handle);
        self.carry(s, out, tx);
    }

    fn drag(&self, s: &mut S, handle: HandleId, d: &Drag, tx: &mut Tx, dir: LayoutDirection) {
        let state = (self.lens.split)(s).1;
        match d.phase {
            Phase::Down => {
                let Some(projection) = Projection::new(state, dir) else {
                    return;
                };
                let Some(at) = projection.position(d.window_point()) else {
                    return;
                };
                let began = state.model.begin_drag(handle, at);
                if let Some(drag) = began.drag {
                    state.capture = Some(Capture {
                        drag,
                        handle,
                        projection,
                    });
                }
                self.carry(s, began.outcome, tx);
            }
            Phase::Move => {
                let Some(capture) = state.capture.filter(|c| c.handle == handle) else {
                    return;
                };
                if let Some(at) = capture.projection.position(d.window_point()) {
                    let out = state.model.drag_to(capture.drag, at);
                    self.carry(s, out, tx);
                }
            }
            Phase::Up => {
                let Some(capture) = state.capture.filter(|c| c.handle == handle) else {
                    return;
                };
                if d.cancelled() {
                    let out = state.model.end_drag(capture.drag, DragEnd::Cancel);
                    self.carry(s, out, tx);
                    return;
                }
                if let Some(at) = capture.projection.position(d.window_point()) {
                    let out = state.model.drag_to(capture.drag, at);
                    self.carry(s, out, tx);
                }
                let out = (self.lens.split)(s)
                    .1
                    .model
                    .end_drag(capture.drag, DragEnd::Commit);
                self.carry(s, out, tx);
            }
        }
    }

    fn carry(&self, s: &mut S, out: Outcome, tx: &mut Tx) -> bool {
        (self.lens.split)(s).1.drop_capture_unless_dragging();
        if out.changed.is_some() {
            tx.instant();
        }
        if let (Some(callback), Some(sizes)) = (&self.change, out.changed) {
            callback(s, &sizes, tx);
        }
        if let (Some(callback), Some(sizes)) = (&self.commit, out.committed) {
            callback(s, &sizes, tx);
        }
        out.handled
    }
}
