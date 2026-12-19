//! Pickers/Color picker: an `Area`, a `Slider` and a `NumberInput` for each channel, a text field
//! and swatches, all on one `ColorPicker`. It connects them as `ui_behaviors::color_picker` says,
//! so an app can start from it: [`ColorStory::moved`] takes a part's change, [`ColorStory::settled`]
//! the end of a gesture, and [`ColorStory::show`] keeps the parts on one color.

use std::array;
use std::cell::Cell;
use std::f32::consts::FRAC_PI_2;

use rune::{
    Color as Paint, Cx, Direction, El, Key, KeyEvent, TextEdit, Tx, col, el, row, text_input,
};
use rune_ui_behaviors::testing::{
    AreaPattern, ExpectedAreaAxis, ExpectedOrientation, ExpectedThumb, Pattern, SliderPattern,
};
use rune_ui_behaviors::{
    Area, AreaState, Lens, NumberInput, NumberInputState, Slider, SliderState, ThumbSize, lens,
};
use ui_behaviors::area::Reason;
use ui_behaviors::color::{Color, Space};
use ui_behaviors::color_picker::{Channel, ColorPicker};
use ui_behaviors::number::Separators;
use ui_behaviors::{
    Area as AreaModel, LayoutDirection, NumberInput as FieldModel, Point, Slider as SliderModel,
    slider,
};

use super::area::{readout, reason, tints_and_shades, written};
use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

const AREA: &str = "area";
const THUMB: f32 = 16.0;
/// A slider's track, in points: its length, what a press can hit across it, and its line.
const TRACK: (f32, f32) = (180.0, 24.0);
const LINE: f32 = 10.0;

/// What the swatches offer.
const SWATCHES: [&str; 8] = [
    "#ef4444", "#f97316", "#eab308", "#22c55e", "#14b8a6", "#3b82f6", "#a855f7", "white",
];

struct Config {
    space: Space,
    start: &'static str,
    /// Saturation and brightness on an area, for HSV.
    area: bool,
    rows: &'static [Row],
    rtl: bool,
}

/// A channel's slider and field, by their keys. [`ColorStory`] has their states at the same place.
#[derive(Clone, Copy)]
struct Row {
    channel: Channel,
    slider: &'static str,
    field: &'static str,
}

const HSV: Config = Config {
    space: Space::Hsv,
    start: "#528fcc",
    area: true,
    rows: &[
        Row {
            channel: Channel::Hue,
            slider: "hue",
            field: "hue-number",
        },
        Row {
            channel: Channel::Alpha,
            slider: "alpha",
            field: "alpha-number",
        },
    ],
    rtl: false,
};

const RGB: Config = Config {
    space: Space::Srgb,
    start: "#3b82f6",
    area: false,
    rows: &[
        Row {
            channel: Channel::Red,
            slider: "red",
            field: "red-number",
        },
        Row {
            channel: Channel::Green,
            slider: "green",
            field: "green-number",
        },
        Row {
            channel: Channel::Blue,
            slider: "blue",
            field: "blue-number",
        },
    ],
    rtl: true,
};

/// A part that holds its own value, by its place in [`Config::rows`].
#[derive(Clone, Copy, PartialEq)]
enum Part {
    Slider(usize),
    Field(usize),
}

pub struct ColorStory {
    config: &'static Config,
    picker: ColorPicker,
    area: AreaState,
    sliders: Vec<SliderState>,
    fields: Vec<NumberInputState>,
    text: TextEdit,
    changes: usize,
    saves: usize,
    area_commits: Vec<String>,
    refuse: bool,
    app_keys: usize,
    /// The count the view last showed, as in the area's story.
    shown_keys: Cell<usize>,
    slot: Slot,
}

staged!(ColorStory);

fn build(config: &'static Config) -> ColorStory {
    let start = Color::parse(config.start).expect("a color");
    let picker = ColorPicker::new(config.space, start);
    let grid = |channel: Channel| channel.grid(config.space).expect("a channel of the space");
    let value = |channel| picker.channel(channel).expect("a channel of the space");
    let slider = |row: &Row| {
        let grid = grid(row.channel);
        let grid = slider::Grid::new(grid.min(), grid.max(), grid.step()).expect("a grid");
        SliderState::new(SliderModel::new(grid, [value(row.channel)]).expect("one value"))
    };
    let field = |row: &Row| {
        let separators = Separators::new('.', None).expect("readable separators");
        let model = FieldModel::new(grid(row.channel), separators, value(row.channel));
        NumberInputState::new(model.expect("a number"))
    };
    let percent = Channel::Saturation.grid(Space::Hsv).expect("HSV's own");
    ColorStory {
        config,
        picker,
        area: AreaState::new(AreaModel::new(percent.clone(), percent)),
        sliders: config.rows.iter().map(slider).collect(),
        fields: config.rows.iter().map(field).collect(),
        text: TextEdit::new(picker.value().hex()),
        changes: 0,
        saves: 0,
        area_commits: Vec::new(),
        refuse: false,
        app_keys: 0,
        shown_keys: Cell::new(0),
        slot: Slot::default(),
    }
}

impl ColorStory {
    fn channel(&self, channel: Channel) -> f64 {
        self.picker
            .channel(channel)
            .expect("the story shows its space's channels")
    }

    fn point(&self) -> Point {
        Point::new(
            self.channel(Channel::Saturation),
            self.channel(Channel::Brightness),
        )
    }

    /// The user moved channels with a part, live. Text typed and not taken yet comes first, as
    /// when focus leaves its field: a press on the area changes the color before focus moves, and
    /// a screen reader's step on any part moves no focus.
    fn moved(&mut self, moves: &[(Channel, f64)], by: Option<Part>) {
        self.take_text();
        let mut changed = false;
        for &(channel, to) in moves {
            changed |= self.picker.set_channel(channel, to);
        }
        self.changes += usize::from(changed);
        self.show(by);
    }

    /// The user picked a whole color.
    fn picked(&mut self, color: Color) {
        self.changes += usize::from(self.picker.pick(color));
        self.settled();
    }

    /// A gesture ended, and an app would save the value now.
    fn settled(&mut self) {
        self.saves += usize::from(self.picker.settle().is_some());
        self.show(None);
    }

    /// Writes the color to every part that holds its own value, but the one that made the change
    /// and those that have the value already. Setting a slider ends its drag, and setting a number
    /// input drops half-typed text, which a screen reader's step on another part leaves there. The
    /// area and the swatches read the color each time they are drawn.
    fn show(&mut self, except: Option<Part>) {
        for (index, row) in self.config.rows.iter().enumerate() {
            let value = self.channel(row.channel);
            let shown = self.sliders[index].model().values();
            if except != Some(Part::Slider(index)) && shown != [value] {
                let set = slider(self.config, index).set_values(self, [value]);
                set.expect("one value for one thumb");
            }
            let shown = self.fields[index].model().value();
            if except != Some(Part::Field(index)) && shown != value {
                let set = field(self.config, index).set_value(self, value);
                set.expect("a channel is a number");
            }
        }
        if self.typing() {
            self.text.replace_text(self.picker.value().hex());
        }
    }

    /// The text field shows something else than the color.
    fn typing(&self) -> bool {
        self.text.text != self.picker.value().hex()
    }

    /// Takes the typed color, or puts the text back when it isn't one.
    fn take_text(&mut self) {
        if !self.typing() {
            return;
        }
        match Color::parse(&self.text.text) {
            Some(color) => self.picked(color),
            None => self.show(None),
        }
    }
}

fn slider_at<const I: usize>() -> Lens<ColorStory, (), SliderState> {
    Lens::new(
        |s: &ColorStory| (&(), &s.sliders[I]),
        |s: &mut ColorStory| (&(), &mut s.sliders[I]),
    )
}

fn field_at<const I: usize>() -> Lens<ColorStory, (), NumberInputState> {
    Lens::new(
        |s: &ColorStory| (&(), &s.fields[I]),
        |s: &mut ColorStory| (&(), &mut s.fields[I]),
    )
}

fn area() -> Area<ColorStory> {
    Area::new(AREA, lens!(ColorStory => area), ColorStory::point)
        .axis_labels(Channel::Saturation.label(), Channel::Brightness.label())
        .on_change(|s: &mut ColorStory, change, _: &mut Tx| {
            if s.refuse {
                return false;
            }
            // A step moves one axis. The other number is the one the area showed, from before
            // any text that this change takes first.
            let Point { x, y } = change.value;
            let step = change.reason == Reason::StepKey;
            let mut moves = vec![(Channel::Saturation, x), (Channel::Brightness, y)];
            moves.retain(|&(channel, to)| !step || to != s.channel(channel));
            s.moved(&moves, None);
            true
        })
        .on_commit(|s: &mut ColorStory, commit, _: &mut Tx| {
            let entry = format!("{} ({})", written(commit.value), reason(commit.reason));
            s.area_commits.push(entry);
            s.settled();
        })
}

fn slider(config: &'static Config, index: usize) -> Slider<ColorStory> {
    let lens = [slider_at::<0>, slider_at::<1>, slider_at::<2>][index]();
    let Row {
        channel, slider, ..
    } = config.rows[index];
    Slider::new(slider, lens)
        .thumb_size(ThumbSize::new(THUMB, THUMB).expect("a thumb size"))
        .value_text(move |s: &ColorStory, _| s.picker.words(channel).unwrap_or_default())
        .on_change(move |s: &mut ColorStory, change, _: &mut Tx| {
            s.moved(&[(channel, change.value())], Some(Part::Slider(index)));
        })
        .on_commit(|s: &mut ColorStory, _, _: &mut Tx| s.settled())
}

fn field(config: &'static Config, index: usize) -> NumberInput<ColorStory> {
    let lens = [field_at::<0>, field_at::<1>, field_at::<2>][index]();
    let Row { channel, field, .. } = config.rows[index];
    NumberInput::new(field, lens)
        .text_style(look::BODY)
        .on_change(move |s: &mut ColorStory, value, _: &mut Tx| {
            s.moved(&[(channel, value)], Some(Part::Field(index)));
        })
        .on_commit(|s: &mut ColorStory, _, _: &mut Tx| s.settled())
}

/// The color as text. Enter and focus leaving take it. Escape puts it back, and one with nothing
/// to put back is Rune's, which leaves the field.
fn text_field(p: Pal, s: &ColorStory) -> El {
    let input = text_input(&s.text, look::BODY)
        .single_line()
        .key("text")
        .label("Color")
        .dir(Direction::Ltr)
        .on_edit(|s: &mut ColorStory| &mut s.text)
        .on_submit(|s: &mut ColorStory, _: &mut Tx| s.take_text())
        .on_focus_change(|s: &mut ColorStory, focused, _: &mut Tx| {
            if !focused {
                s.take_text();
            }
        })
        .on_input_key(|s: &mut ColorStory, ev: &KeyEvent, _: &mut Tx| {
            let back = ev.key == Key::Escape && s.typing() && !s.text.is_composing();
            if back {
                s.show(None);
            }
            back
        });
    look::field(p, input).w(120.0)
}

/// Radios whose arrows move focus and pick nothing, unlike our `RadioGroup`'s: trying a color on
/// is a press. Their key handler takes nothing. It keeps them Tab stops with Full Keyboard Access
/// off.
fn swatches(p: Pal, s: &ColorStory) -> El {
    let colors = SWATCHES.map(|text| Color::parse(text).expect("a color"));
    let selected = s.picker.selected(&colors);
    let swatch = |(index, color): (usize, Color)| {
        let checked = selected == Some(index);
        el().key(format!("swatch/{index}"))
            .role("radio")
            .label(color.describe().to_string())
            .size(26.0, 26.0)
            .radius(if checked { look::RADIUS } else { 13.0 })
            .fill(paint(color))
            .outline(
                1.0,
                if checked { 2.0 } else { 0.0 },
                if checked { p.text } else { p.line },
            )
            .focus_ring(2.0, 2.0, p.accent)
            .checked(checked)
            .position_in_set(index + 1, colors.len())
            .focusable(true)
            .focus_selected(checked)
            .on_key(|_: &mut ColorStory, _: &KeyEvent, _: &mut Tx| false)
            .on_press(move |s: &mut ColorStory| s.picked(color))
    };
    row()
        .key("swatches")
        .role("radiogroup")
        .label("Swatches")
        .orientation(rune::Orientation::Horizontal)
        .focus_group()
        .no_focus_follows()
        .gap(8.0)
        .children(colors.into_iter().enumerate().map(swatch))
}

/// The value over black and white, which show through as its opacity falls.
fn preview(p: Pal, value: Color) -> El {
    let (w, h) = (48.0, look::CONTROL);
    let halves = [
        (0.0, Paint::BLACK),
        (0.5, Paint::BLACK),
        (0.5, Paint::WHITE),
        (1.0, Paint::WHITE),
    ];
    el().key("preview")
        .role("img")
        .label(value.describe().to_string())
        .size(w, h)
        .radius(look::RADIUS)
        .linear_gradient(FRAC_PI_2, halves)
        .outline(1.0, 0.0, p.line)
        .child(
            el().absolute(0.0, 0.0)
                .size(w, h)
                .radius(look::RADIUS)
                .fill(paint(value)),
        )
}

fn paint(color: Color) -> Paint {
    let [r, g, b, a] = color.rgba8();
    Paint::srgba_u8(r, g, b, a)
}

fn knob(p: Pal, fill: Paint, disabled: bool) -> El {
    el().radius(THUMB / 2.0)
        .fill(fill)
        .outline(2.0, 0.0, if disabled { p.faint } else { Paint::WHITE })
        .shadow(1.0, 4.0, Paint::BLACK.alpha(0.6))
        .focus_ring(2.0, 3.0, p.accent)
}

/// A slider's track: the color at each value of `channel`. The hue's shows the hues themselves,
/// since a gray has the same look at each.
fn track(p: Pal, s: &ColorStory, channel: Channel) -> El {
    const STOPS: usize = 7;
    let mut picker = s.picker;
    picker.set_channel(Channel::Alpha, 100.0);
    if channel == Channel::Hue {
        picker.set_channel(Channel::Saturation, 100.0);
        picker.set_channel(Channel::Brightness, 100.0);
    }
    let max = channel
        .grid(s.config.space)
        .expect("a channel of the space")
        .max();
    let stops: [(f32, Paint); STOPS] = array::from_fn(|i| {
        let along = i as f32 / (STOPS - 1) as f32;
        picker.set_channel(channel, max * f64::from(along));
        (along, paint(picker.value()))
    });
    let (w, h) = TRACK;
    el().size(w, h).child(
        el().absolute(0.0, (h - LINE) / 2.0)
            .size(w, LINE)
            .radius(LINE / 2.0)
            .outline(1.0, 0.0, p.line)
            // Rune turns it around right to left, as it does the thumb.
            .linear_gradient(FRAC_PI_2, stops),
    )
}

fn view(s: &ColorStory, cx: &mut Cx<ColorStory>) -> El {
    s.shown_keys.set(s.app_keys);
    let p = look::pal(cx);
    let config = s.config;
    let value = s.picker.value();
    let fill = Paint {
        a: 1.0,
        ..paint(value)
    };
    let (dir, page_dir) = match config.rtl {
        true => (LayoutDirection::RightToLeft, Direction::Rtl),
        false => (LayoutDirection::LeftToRight, Direction::Ltr),
    };
    let plane = config.area.then(|| {
        let hue = Color::new(Space::Hsv, [s.channel(Channel::Hue), 100.0, 100.0], 1.0);
        let surface = tints_and_shades(paint(hue.expect("finite numbers")));
        let area = area().thumb(move |_, t| knob(p, fill, t.disabled)).view(
            s,
            cx,
            "Saturation and brightness",
            dir,
            surface,
        );
        row()
            .on_key(|s: &mut ColorStory, _: &KeyEvent, _: &mut Tx| {
                s.app_keys += 1;
                false
            })
            .child(area)
    });
    let channels = config.rows.iter().enumerate().map(|(index, row_of)| {
        let name = row_of.channel.label();
        let slider = slider(config, index)
            .thumb(move |_, t| knob(p, fill, t.disabled))
            .view(s, cx, name, dir, track(p, s, row_of.channel));
        let number = field(config, index)
            .field(move |_, field| look::field(p, field).w(56.0))
            .view(s, cx, name)
            .field;
        row()
            .gap(16.0)
            .center_y()
            .child(look::label(p, name).w(40.0).a11y_hidden())
            .child(slider)
            .child(number)
    });
    let controls = col().gap(10.0).children(channels).child(
        row()
            .gap(16.0)
            .center_y()
            .child(look::label(p, "Color").w(40.0).a11y_hidden())
            .child(text_field(p, s))
            .child(preview(p, value)),
    );
    let mut buttons = row()
        .gap(8.0)
        .child(look::stop::<ColorStory>(p, "after", "After"));
    let mut readouts = look::readouts()
        .child(look::readout(p, "changes", "Changes", s.changes))
        .child(look::readout(p, "saves", "Saves", s.saves));
    if config.area {
        let locked = s.area.model().disabled();
        let refuse = match s.refuse {
            true => "Take the area's changes",
            false => "Refuse the area's changes",
        };
        buttons = buttons
            .child(
                look::button(p, "Lock the area")
                    .key("lock")
                    .role("button")
                    .label("Lock the area")
                    .checked(locked)
                    .on_press(|s: &mut ColorStory, tx: &mut Tx| {
                        let locked = s.area.model().disabled();
                        area().set_disabled(s, !locked, tx);
                    }),
            )
            .child(
                look::button(p, refuse)
                    .key("refuse")
                    .role("button")
                    .label(refuse)
                    .on_press(|s: &mut ColorStory| s.refuse = !s.refuse),
            );
        readouts = readouts
            .child(readout(p, "value", "Area", written(s.point()), 50.0))
            .child(readout(
                p,
                "area-commits",
                "Its commits",
                s.area_commits.join("; "),
                180.0,
            ))
            .child(readout(
                p,
                "app-keys",
                "Its keys that reached the app",
                s.app_keys.to_string(),
                20.0,
            ));
    }
    let note = "Drag a thumb, or focus it and press the arrows. Type a number, or any CSS color \
                such as teal, #0a84ff or oklch(0.7 0.1 200), and press Enter. Escape puts typed \
                text back. The arrows move between the swatches, and Space picks one.";
    look::page(p, "Color picker", note)
        .child(row().child(look::stop::<ColorStory>(p, "before", "Before")))
        .child(
            row()
                .gap(24.0)
                .center_y()
                .px(THUMB / 2.0)
                .py(THUMB / 2.0)
                .children(plane)
                .child(controls),
        )
        .child(swatches(p, s))
        .child(buttons)
        .child(readouts)
        .dir(page_dir)
}

fn poll(s: &mut ColorStory, _: f64, _: &mut Tx) -> bool {
    s.app_keys != s.shown_keys.get()
}

fn area_pattern(_: &ColorStory) -> Pattern {
    let axis = |label: &str| ExpectedAreaAxis {
        min: 0.0,
        max: 100.0,
        step: 1.0,
        label: Some(label.to_owned()),
    };
    Pattern::Area(Box::new(AreaPattern {
        surface_key: AREA.into(),
        thumb_key: format!("{AREA}/thumb"),
        name: "Saturation and brightness".into(),
        before_key: "before".into(),
        after_key: "hue/thumb/0".into(),
        x: axis("Saturation"),
        y: axis("Brightness"),
        initial: (60.0, 80.0),
        value_text: None,
        rtl: false,
        value_key: "value".into(),
        commits_key: "area-commits".into(),
        app_keys_key: "app-keys".into(),
        refuse_key: "refuse".into(),
        disable_key: "lock".into(),
    }))
}

fn red_pattern(_: &ColorStory) -> Pattern {
    Pattern::Slider(Box::new(SliderPattern {
        group_key: "red".into(),
        name: "Red".into(),
        before_key: "before".into(),
        after_key: "red-number".into(),
        thumbs: vec![ExpectedThumb {
            key: "red/thumb/0".into(),
            name: "Red".into(),
            initial: 59.0,
            value_text: |v| format!("{v}"),
        }],
        min: 0.0,
        max: 255.0,
        step: 1.0,
        large_steps: 10,
        gap_steps: 0,
        orientation: ExpectedOrientation::Horizontal,
        rtl: true,
        thumbs_inside: false,
        disabled: false,
        changes_key: "changes".into(),
        commits_key: "saves".into(),
    }))
}

const HSV_KEYS: &[Step] = &[
    Step::key(Press::Tab, "Tab onto the area's thumb"),
    Step::key(Press::Right, "Right adds 1% saturation"),
    Step::key(Press::PageDown, "Page Down takes 10% brightness off"),
    Step::key(Press::Tab, "Tab to the hue"),
    Step::key(Press::PageUp, "Page Up adds ten degrees"),
    Step::key(Press::Tab, "Tab to the hue's number"),
    Step::key(Press::Text("a"), "Select the text").cmd(),
    Step::key(Press::Text("3"), "Typing moves the hue live"),
    Step::key(Press::Text("0"), "30 degrees, an orange"),
    Step::key(Press::Tab, "Tab to the opacity"),
    Step::key(Press::PageDown, "Page Down takes 10% off"),
    Step::key(Press::Tab, "Tab to its number"),
    Step::key(Press::Tab, "Tab to the color as text"),
    Step::key(Press::Text("a"), "Select the text").cmd(),
    Step::key(Press::Text("t"), "Type a name"),
    Step::key(Press::Text("e"), "te"),
    Step::key(Press::Text("a"), "tea"),
    Step::key(Press::Text("l"), "teal"),
    Step::key(Press::Enter, "Enter takes it, and every part follows"),
    Step::key(Press::Tab, "Tab to the swatches"),
    Step::key(Press::Right, "Right moves on and picks nothing"),
    Step::key(Press::Space, "Space picks"),
    Step::key(Press::Tab, "Tab leaves"),
];

const RGB_KEYS: &[Step] = &[
    Step::key(Press::Tab, "Tab to the red"),
    Step::key(Press::Left, "Left steps up, right to left"),
    Step::key(Press::Home, "Home takes it to 0"),
    Step::key(Press::Tab, "Tab to its number"),
    Step::key(Press::Text("a"), "Select the text").cmd(),
    Step::key(Press::Text("1"), "Type 1"),
    Step::key(Press::Text("2"), "12"),
    Step::key(Press::Text("0"), "120"),
    Step::key(Press::Escape, "Escape puts back 0"),
    Step::key(Press::Tab, "Tab to the green"),
    Step::key(Press::Right, "Right steps down"),
];

pub static DEF: Def<ColorStory> = Def {
    path: "Pickers/Color picker",
    init: || build(&HSV),
    view,
    poll: Some(poll),
    size: (720.0, 560.0),
    widget: "text",
    variants: &[
        Variant {
            name: "Area and opacity",
            apply: |_| {},
            start: "before",
            script: HSV_KEYS,
            pattern: Some(area_pattern),
        },
        Variant {
            name: "Red, green and blue",
            apply: |s| *s = build(&RGB),
            start: "before",
            script: RGB_KEYS,
            pattern: Some(red_pattern),
        },
    ],
};
