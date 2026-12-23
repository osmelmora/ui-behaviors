use std::rc::Rc;

use rune::{
    ClipboardContent, Color, Cx, El, InputMode, KeyEvent, TextEdit, TextStyle, Tx, row, text,
    text_input,
};
use ui_behaviors::LayoutDirection;
use ui_behaviors::date::Date;
use ui_behaviors::segments::{Layout, Outcome, Part, Segment, Segments, Unit, Value};
use ui_behaviors::time::{DateTime, Time};

use crate::keys::{self, Keys};
use crate::layer::Layer;
use crate::lens::Lens;

/// A [`SegmentsInput`] that holds a [`Date`].
pub type DateInput<S> = SegmentsInput<S, Date>;
/// A [`SegmentsInput`] that holds a [`DateTime`].
pub type DateTimeInput<S> = SegmentsInput<S, DateTime>;
/// A [`SegmentsInput`] that holds a [`Time`].
pub type TimeInput<S> = SegmentsInput<S, Time>;

/// A date or time input's state for the app to store: the [`Segments`] and an editor for each
/// segment. Change it with [`SegmentsInput::update`], which also writes the editors, so the
/// model is read-only from here.
pub struct SegmentsInputState<V: Value> {
    model: Segments<V>,
    /// Each segment's field, by [`Unit`].
    editors: [TextEdit; 7],
}

impl<V: Value> SegmentsInputState<V> {
    /// Wraps `model`, its segments in the fields.
    pub fn new(model: Segments<V>) -> Self {
        let mut state = SegmentsInputState {
            model,
            editors: Default::default(),
        };
        state.write_editors();
        state
    }

    /// The model, read-only. Change it with [`SegmentsInput::update`].
    pub fn model(&self) -> &Segments<V> {
        &self.model
    }

    /// What `unit`'s field shows.
    fn shown(&self, unit: Unit) -> String {
        let segment = self.model.segment(unit);
        segment.map_or(String::new(), |segment| segment.text)
    }

    /// Writing an editor forgets its undo steps and ends its composition, so one that already
    /// shows its segment is left alone. One the layout doesn't show starts over: an editor
    /// remembers its focus, and Rune would give it back as soon as the layout shows it again.
    fn write_editors(&mut self) {
        let units = units(self.model.layout());
        for (at, editor) in self.editors.iter_mut().enumerate() {
            if !units.iter().any(|&unit| unit as usize == at) {
                *editor = TextEdit::default();
            }
        }
        for unit in units {
            let shown = self.shown(unit);
            let editor = &mut self.editors[unit as usize];
            if editor.text != shown {
                editor.replace_text(shown);
            }
        }
    }
}

/// The words a date or time input reads, each from the app's root state `S`. The defaults are
/// English, as in vercel-labs/ui.
pub struct SegmentWords<S> {
    /// A segment's name: "month", "AM/PM".
    pub unit: fn(&S, Unit) -> String,
    /// What describes an empty segment: "Empty".
    pub empty: fn(&S) -> String,
    /// What an empty segment shows: "––", and "––––" for a year.
    pub placeholder: fn(&S, Unit) -> String,
}

impl<S> Clone for SegmentWords<S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S> Copy for SegmentWords<S> {}

impl<S> Default for SegmentWords<S> {
    fn default() -> Self {
        SegmentWords {
            unit: |_, unit| {
                match unit {
                    Unit::Year => "year",
                    Unit::Month => "month",
                    Unit::Day => "day",
                    Unit::Hour => "hour",
                    Unit::Minute => "minute",
                    Unit::Second => "second",
                    Unit::DayPeriod => "AM/PM",
                }
                .to_owned()
            },
            empty: |_| "Empty".to_owned(),
            placeholder: |_, unit| match unit {
                Unit::Year => "––––".to_owned(),
                _ => "––".to_owned(),
            },
        }
    }
}

/// One segment as the kit draws it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct SegmentView {
    /// What it holds.
    pub unit: Unit,
    /// It holds nothing, and its field shows the placeholder.
    pub empty: bool,
    /// Typing goes here. The field's caret is hidden, so this is all that shows it.
    pub focused: bool,
    /// The whole value has a [`Problem`](ui_behaviors::segments::Problem), so every segment
    /// reads invalid.
    pub invalid: bool,
    /// The input is disabled.
    pub disabled: bool,
    /// The input is read-only.
    pub read_only: bool,
}

type RenderSegment<S> = Rc<dyn Fn(&S, &SegmentView, El) -> El>;
type RenderLiteral<S> = Rc<dyn Fn(&S, &str) -> El>;
type Decorate<S> = Rc<dyn Fn(&S, El) -> El>;
type Today<S> = Rc<dyn Fn(&S) -> Option<Date>>;
type Change<S, V> = Rc<dyn Fn(&mut S, Option<V>, &mut Tx)>;

/// A date or a time typed in segments, over the app's [`SegmentsInputState`] in its root state
/// `S`, by vercel's date input and time input. [`DateInput`], [`TimeInput`] and
/// [`DateTimeInput`] name it by what it holds. A cheap descriptor. Build it where needed, in
/// `view` and in a handler that sets the value.
///
/// **The segments.** Each unit of the [`Layout`] is a text field of its own with the role
/// `spinbutton`, named by [`SegmentWords::unit`], whose range is what it can hold. An empty one
/// has no number and is described as "Empty". Each is a Tab stop. The text between them is hidden
/// from assistive technology, and a group with a name holds them all. A value past the bounds or
/// on an unavailable date stays, and every segment reads invalid.
///
/// **Typing.** `ui-behaviors` reads what each edit adds, as [`Segments::typed`] says, writes the
/// segment back and moves focus on when the segment is done. The caret stays after the text,
/// wherever a press or Select All puts it, and is hidden. Were the segment selected instead, as
/// vercel's is, Rune would hear nothing when the same digit is typed again, as in 11. A paste
/// fills every segment, and text an assistive technology sets in one runs on into the next, as
/// when a whole date is dictated. While an input method composes, the segment and its keys are the
/// input method's, and its commit is typed whole.
///
/// **Keys.** See [`Segments::on_key`]. Enter settles the digits being typed, reports the value and
/// goes on, so a form's default button hears it. Escape, Tab and shortcuts go on too. The keys go
/// through [`Layer::field`], so Escape closes the popup the input is in.
///
/// **Presses.** One beside the segments focuses the nearest, without the ring, and Click from an
/// assistive technology focuses the first.
///
/// **For the app's language** the app supplies the layout, whose parts give the order, the
/// separators and the names of AM and PM, and the [`SegmentWords`]. The direction is the
/// [`Layer`]'s. [`rune::system_hour_cycle`] says which clock the system uses:
///
/// ```
/// use ui_behaviors::segments::{Clock, Layout, Precision};
///
/// let clock = match rune::system_hour_cycle().is_24_hour() {
///     true => Clock::TwentyFour,
///     false => Clock::Twelve { am: "AM".into(), pm: "PM".into() },
/// };
/// let layout = Layout::time(clock, Precision::Minute);
/// # assert!(!layout.parts().is_empty());
/// ```
///
/// **Handlers.** The adapter takes a segment's `on_edit`, `on_input_change`,
/// `on_input_selection`, `on_input_key`, `on_input_paste`, `on_focus_change`, `on_step` and
/// `on_set_value`, and the group's press. Free for the kit are a segment's `on_input_press`,
/// `on_input_copy`, `on_submit` and `on_key_up`, and the group's `on_focus_within_change` and
/// `description`, where [`Field::control`](crate::Field::control) puts a hint and an error.
///
/// Where this differs from vercel, beyond the model's differences ([`ui_behaviors::segments`]):
///
/// - "Empty" is an empty segment's description. vercel makes it the value's text, which in Rune
///   is always the editor's own.
/// - The caret stays after the text, where vercel selects the whole segment, so no text is ever
///   selected and Copy copies nothing. The kit paints the focused segment from
///   [`SegmentView::focused`].
/// - Nothing in a segment can be undone. vercel leaves undo to the browser.
/// - A press beside the segments of a read-only input focuses the nearest too, as a press on one
///   does. vercel ignores it.
///
/// Limitations:
///
/// - Touch keyboards and dictation are untested on a device. On iOS Rune drops an edit made for a
///   field that focus has left, so a character that arrives in the same frame as one that moved
///   focus on may be lost there.
/// - A press or Tab while an input method composes types what it composed. When that fills the
///   segment, focus goes to the next one, not where the press or Tab sent it.
/// - An input method that corrects part of a segment types it afresh: 27 over the 26 of 2026 is
///   the year 27. The caret leaves the part it selected before it commits.
/// - Text an assistive technology sets that starts with what the segment shows reads as typed
///   after it. In a month that shows 12, 12262027 types 262027.
/// - Text dropped on a segment is ignored, as in vercel, but takes focus there. Text dragged out
///   of another text field with a move is gone from that field.
pub struct SegmentsInput<S, V: Value> {
    wiring: Wiring<S, V>,
    name: Option<String>,
    words: SegmentWords<S>,
    style: TextStyle,
    placeholder: Color,
    segment: RenderSegment<S>,
    literal: RenderLiteral<S>,
    root: Decorate<S>,
}

struct Wiring<S, V: Value> {
    keys: Keys,
    lens: Lens<S, (), SegmentsInputState<V>>,
    today: Option<Today<S>>,
    change: Option<Change<S, V>>,
}

impl<S, V: Value> Clone for Wiring<S, V> {
    fn clone(&self) -> Self {
        Wiring {
            keys: self.keys,
            lens: self.lens,
            today: self.today.clone(),
            change: self.change.clone(),
        }
    }
}

impl<S: 'static, V: Value> SegmentsInput<S, V> {
    /// `scope` keys the group and prefixes the segments' keys: `scope/year`, `scope/month`,
    /// `scope/day`, `scope/hour`, `scope/minute`, `scope/second` and `scope/day-period`. Unique in
    /// the window.
    pub fn new(scope: &'static str, lens: Lens<S, (), SegmentsInputState<V>>) -> Self {
        SegmentsInput {
            wiring: Wiring {
                keys: Keys::new(scope),
                lens,
                today: None,
                change: None,
            },
            name: None,
            words: SegmentWords::default(),
            style: TextStyle::new(14.0, 400.0),
            placeholder: Color::srgb(0x757575),
            segment: Rc::new(|_, _, field| field),
            literal: Rc::new(|_, literal| text(literal)),
            root: Rc::new(|_, root| root),
        }
    }

    /// The name assistive technology reads for the group, such as "Due date". Default: "Date",
    /// "Time" or "Date and time", by what the layout shows.
    pub fn label(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// The input's words, in the app's language.
    pub fn words(mut self, words: SegmentWords<S>) -> Self {
        self.words = words;
        self
    }

    /// Today, where an empty date segment starts when it's stepped, and whose year a pasted date
    /// without one takes. Without it, an empty segment starts at its first or last number.
    pub fn today(mut self, today: impl Fn(&S) -> Option<Date> + 'static) -> Self {
        self.wiring.today = Some(Rc::new(today));
        self
    }

    /// The segments' text style. Default: 14 points, regular.
    pub fn text_style(mut self, style: TextStyle) -> Self {
        self.style = style;
        self
    }

    /// The placeholder's color. Default: `#757575`, which reads on a light and a dark ground.
    pub fn placeholder_color(mut self, color: Color) -> Self {
        self.placeholder = color;
        self
    }

    /// The kit's look of one segment. It sizes and paints the text field it is handed, and shows
    /// which one has focus. The adapter adds its key, role, name, states and handlers afterwards,
    /// so the kit sets none of those.
    pub fn segment(mut self, decorate: impl Fn(&S, &SegmentView, El) -> El + 'static) -> Self {
        self.segment = Rc::new(decorate);
        self
    }

    /// The kit's look of the text between segments. Default: the text alone.
    pub fn literal(mut self, render: impl Fn(&S, &str) -> El + 'static) -> Self {
        self.literal = Rc::new(render);
        self
    }

    /// The kit's box around the row of segments it is handed. A press on it counts as one beside
    /// the segments.
    pub fn root(mut self, decorate: impl Fn(&S, El) -> El + 'static) -> Self {
        self.root = Rc::new(decorate);
        self
    }

    /// Called with the value after a user changes it: `None` when a segment empties. Digits that
    /// another could follow hold it back, so typing 2026 calls it once. Not called for
    /// [`SegmentsInput::update`].
    pub fn on_change(mut self, callback: impl Fn(&mut S, Option<V>, &mut Tx) + 'static) -> Self {
        self.wiring.change = Some(Rc::new(callback));
        self
    }

    /// The input, laid out in `layer`'s direction. `layer` is the level it is drawn in: the
    /// page's, or the one of the popup it is in.
    pub fn view(&self, s: &S, cx: &Cx<S>, layer: &Layer<S>) -> El {
        let wiring = &self.wiring;
        let model = &(wiring.lens.read)(s).1.model;
        let layout = model.layout();
        let parts: Vec<El> = (layout.parts().iter())
            .filter_map(|part| match part {
                Part::Unit(unit) => Some(self.field(s, model.segment(*unit)?, layer)),
                Part::Literal(literal) => Some((self.literal)(s, literal).a11y_hidden()),
            })
            .collect();
        let name = match &self.name {
            Some(name) => name.clone(),
            None => default_name(layout).to_owned(),
        };
        let root = (self.root)(s, row().children(parts))
            .key(wiring.keys.owner())
            .role("group")
            .label(name)
            .dir(keys::rune_dir(layer.direction()));
        if model.disabled() {
            return root;
        }
        let (press, edges) = (wiring.clone(), segment_edges(cx, wiring.keys, layout));
        root.on_background_press(move |_: &mut S, tx: &mut Tx| press.pressed(&edges, tx))
            .preserve_focus_on_press(true)
    }

    /// Changes the model, such as with [`Segments::set_value`], [`Segments::set_layout`] or
    /// [`Segments::set_bounds`], and writes the fields. It calls nothing back, so disable the
    /// input with [`SegmentsInput::set_disabled`].
    pub fn update(&self, s: &mut S, change: impl FnOnce(&mut Segments<V>)) {
        let state = (self.wiring.lens.split)(s).1;
        change(&mut state.model);
        state.write_editors();
    }

    /// Disables or enables the input. Disabled, it takes no focus. Disabling it settles the digits
    /// being typed first, which may call [`SegmentsInput::on_change`].
    pub fn set_disabled(&self, s: &mut S, disabled: bool, tx: &mut Tx) {
        self.wiring
            .apply(s, tx, |model, _| model.set_disabled(disabled));
    }

    fn field(&self, s: &S, segment: Segment, layer: &Layer<S>) -> El {
        let (wiring, words) = (&self.wiring, &self.words);
        let state = (wiring.lens.read)(s).1;
        let unit = segment.unit;
        let view = SegmentView {
            unit,
            empty: segment.text.is_empty(),
            focused: segment.focused,
            invalid: state.model.problem().is_some(),
            disabled: state.model.disabled(),
            read_only: state.model.read_only(),
        };
        let mode = match unit {
            Unit::DayPeriod => InputMode::Text,
            _ => InputMode::Numeric,
        };
        let number = segment.number.map_or(f64::NAN, f64::from);
        let (lens, dir) = (wiring.lens, layer.direction());
        let (edit, key, focus) = (wiring.clone(), wiring.clone(), wiring.clone());
        let field = text_input(&state.editors[unit as usize], self.style)
            .single_line()
            .placeholder((words.placeholder)(s, unit), self.placeholder);
        let field = (self.segment)(s, &view, field)
            .key(segment_key(wiring.keys, unit))
            .role("spinbutton")
            .label((words.unit)(s, unit))
            .range_value(number, segment.min.into(), segment.max.into())
            .invalid(view.invalid)
            .disabled(view.disabled)
            .read_only(view.read_only)
            .input_mode(mode)
            .caret(Color::TRANSPARENT, Color::TRANSPARENT)
            .on_edit(move |s: &mut S| &mut (lens.split)(s).1.editors[unit as usize])
            .on_input_change(move |s: &mut S, tx: &mut Tx| edit.edited(s, unit, tx))
            .on_input_selection(move |s: &mut S, _: &mut Tx| {
                let editor = &mut (lens.split)(s).1.editors[unit as usize];
                if !editor.is_composing() {
                    editor.set_caret(editor.text.len());
                }
            });
        // Rune offers an assistive technology what it finds a handler for.
        let field = match view.disabled || view.read_only {
            true => field,
            false => self.changeable(unit, field),
        };
        let field = match view.empty {
            true => field.description((words.empty)(s)),
            false => field,
        };
        layer
            .field(field)
            .chain_on_input_key(keys::shows_ring(
                move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| key.key(s, unit, ev, dir, tx),
            ))
            .chain_on_focus_change(move |s: &mut S, focused, tx: &mut Tx| match focused {
                true => (lens.split)(s).1.model.focused(unit),
                false => {
                    focus.apply(s, tx, |model, _| model.blurred(unit));
                }
            })
    }

    /// `field` with the handlers that only change the value.
    fn changeable(&self, unit: Unit, field: El) -> El {
        let (paste, step, set) = (
            self.wiring.clone(),
            self.wiring.clone(),
            self.wiring.clone(),
        );
        field
            .on_input_paste(move |s: &mut S, content: &ClipboardContent, tx: &mut Tx| {
                paste.apply(s, tx, |model, today| model.pasted(content.text(), today));
                true
            })
            .on_step(move |s: &mut S, steps: i32, tx: &mut Tx| {
                // Only assistive technology steps here. A key the model left, Rune's own step
                // would take.
                if !tx.by_keys() {
                    step.apply(s, tx, |model, today| model.stepped(unit, steps, today));
                }
            })
            .on_set_value(move |s: &mut S, number: f64, tx: &mut Tx| {
                set.apply(s, tx, |model, _| model.set_number(unit, number));
            })
    }
}

impl<S: 'static, V: Value> Wiring<S, V> {
    /// Runs `act`, writes the fields, moves focus and reports the value. Returns whether `act`
    /// took its key.
    fn apply(
        &self,
        s: &mut S,
        tx: &mut Tx,
        act: impl FnOnce(&mut Segments<V>, Option<Date>) -> Outcome<V>,
    ) -> bool {
        let today = self.today.as_ref().and_then(|today| today(s));
        let state = (self.lens.split)(s).1;
        let out = act(&mut state.model, today);
        state.write_editors();
        if let Some(unit) = out.focus {
            let ring = tx.by_keys() || tx.focus_visible();
            tx.focus(segment_key(self.keys, unit), ring);
        }
        if let (Some(value), Some(change)) = (out.changed, &self.change) {
            change(s, value, tx);
        }
        out.handled
    }

    /// The editor took an edit. It goes back to what the segment showed, which also forgets the
    /// undo step, and the model says what the edit makes of it.
    fn edited(&self, s: &mut S, unit: Unit, tx: &mut Tx) {
        let state = (self.lens.split)(s).1;
        let shown = state.shown(unit);
        let editor = &mut state.editors[unit as usize];
        // A paste writes the editor, which Rune hears as an edit too.
        if editor.text == shown {
            return;
        }
        // Rune selects the text a drop put in, and no other edit leaves a selection.
        let (start, end) = editor.range();
        let edited = editor.text.clone();
        editor.replace_text(shown.clone());
        if start != end {
            return;
        }
        self.apply(s, tx, |model, _| match edited.strip_prefix(&shown) {
            Some(typed) => model.typed(unit, typed),
            None => model.replaced(unit, &edited),
        });
    }

    fn key(&self, s: &mut S, unit: Unit, ev: &KeyEvent, dir: LayoutDirection, tx: &mut Tx) -> bool {
        if (self.lens.read)(s).1.editors[unit as usize].is_composing() {
            return false;
        }
        let Some(press) = keys::press(ev, tx) else {
            return false;
        };
        self.apply(s, tx, |model, today| model.on_key(unit, &press, dir, today))
    }

    /// A press beside the segments, whose edges are `edges`.
    fn pressed(&self, edges: &[(Unit, f32, f32)], tx: &mut Tx) {
        let at = tx.press_point().map(|press| press.x);
        let off = |&(_, left, right): &(Unit, f32, f32)| {
            at.map_or(0.0, |x| (left - x).max(x - right).max(0.0))
        };
        let nearest = (edges.iter()).min_by(|a, b| off(a).total_cmp(&off(b)));
        if let Some(&(unit, ..)) = nearest {
            tx.focus(segment_key(self.keys, unit), false);
        }
    }
}

fn units<V: Value>(layout: &Layout<V>) -> Vec<Unit> {
    let unit = |part: &Part| match part {
        Part::Unit(unit) => Some(*unit),
        Part::Literal(_) => None,
    };
    layout.parts().iter().filter_map(unit).collect()
}

fn default_name<V: Value>(layout: &Layout<V>) -> &'static str {
    let units = units(layout);
    match (units.contains(&Unit::Year), units.contains(&Unit::Hour)) {
        (true, true) => "Date and time",
        (true, false) => "Date",
        _ => "Time",
    }
}

fn segment_key(keys: Keys, unit: Unit) -> String {
    keys.part(match unit {
        Unit::Year => "year",
        Unit::Month => "month",
        Unit::Day => "day",
        Unit::Hour => "hour",
        Unit::Minute => "minute",
        Unit::Second => "second",
        Unit::DayPeriod => "day-period",
    })
}

/// Each segment's left and right edge, in points from the group's left edge, as layout last put
/// them. Empty before the first layout.
fn segment_edges<S, V: Value>(cx: &Cx<S>, keys: Keys, layout: &Layout<V>) -> Vec<(Unit, f32, f32)> {
    // Every rect is read before any is checked, as in `otp_input::slot_edges`: Rune lays out only
    // the keys a view read.
    let group = cx.layout(keys.owner());
    let segments: Vec<_> = (units(layout).into_iter())
        .map(|unit| (unit, cx.layout(&segment_key(keys, unit))))
        .collect();
    let Some([start, ..]) = group else {
        return Vec::new();
    };
    (segments.into_iter())
        .filter_map(|(unit, rect)| rect.map(|[x, _, w, _]| (unit, x - start, x + w - start)))
        .collect()
}
