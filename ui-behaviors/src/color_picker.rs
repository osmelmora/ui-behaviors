//! A color picker's model: one color that every part of the picker reads and writes, as vercel's
//! `colorPicker` (`packages/core/src/components/color-picker`) holds one.
//!
//! [`ColorPicker`] keeps the color's coordinates in the [`Space`] the picker edits in. So a hue
//! stays while a drag takes the color to gray or black and back. The value the app saves comes
//! from it ([`ColorPicker::value`]), and always fits sRGB. While a gesture is on, an OKLCH color
//! may leave sRGB, so the thumb stays under the pointer. [`ColorPicker::settle`] ends the gesture.
//!
//! # The parts
//!
//! There is no color picker widget. The app builds one from widgets that ship already, and each
//! takes its range, value and words from here:
//!
//! | Part | Widget in `rune-ui-behaviors` | What it takes |
//! | --- | --- | --- |
//! | Color area | `Area` | Two [`Channel::grid`]s as axes, two [`ColorPicker::channel`]s as the value, [`ColorPicker::words`] for its value text |
//! | Channel slider | `Slider` with one thumb | [`Channel::grid`], [`ColorPicker::channel`], and [`ColorPicker::words`] for its value text |
//! | Channel field | `NumberInput` | [`Channel::grid`] and [`ColorPicker::channel`] |
//! | Text field | Rune's `text_input` | [`Color::hex`] or [`Color::css`] of [`ColorPicker::value`]. On Enter and on blur, [`Color::parse`] and [`ColorPicker::pick`] |
//! | Swatches | Rune's `radiogroup`, with `focus_group` and `no_focus_follows` | [`ColorPicker::selected`], [`ColorPicker::pick`] on a press, and [`Color::describe`] for each name |
//! | Preview | Rune's `el` with the role `img` | [`Color::rgba8`] of [`ColorPicker::value`], named by [`Color::describe`] |
//!
//! # Writing to the parts
//!
//! An `Area` reads the app's value each time it draws. A `Slider` and a `NumberInput` own theirs,
//! so the app writes to them after each change, with one exception. Setting a slider's values
//! ends its drag, and setting a number input's value drops half-typed text. So a change must not
//! write back to the part that made it. It must not write to a part that has the color's value
//! already either: a screen reader can step one part while another holds half-typed text. One
//! function that takes the changed part keeps every handler right:
//!
//! ```
//! use ui_behaviors::color::{Color, Space};
//! use ui_behaviors::color_picker::{Channel, ColorPicker};
//! use ui_behaviors::number::Separators;
//! use ui_behaviors::{NumberInput, Slider, slider};
//!
//! #[derive(Clone, Copy, PartialEq)]
//! enum Part {
//!     HueSlider,
//!     HueField,
//! }
//!
//! struct App {
//!     picker: ColorPicker,
//!     slider: Slider,
//!     field: NumberInput,
//!     saved: String,
//! }
//!
//! impl App {
//!     /// Every part but the one that made the change shows the color. One that does already is
//!     /// left alone.
//!     fn show(&mut self, except: Option<Part>) {
//!         let hue = self.picker.channel(Channel::Hue).unwrap();
//!         if except != Some(Part::HueSlider) && self.slider.values() != [hue] {
//!             self.slider.replace_values([hue]).unwrap();
//!         }
//!         if except != Some(Part::HueField) && self.field.value() != hue {
//!             self.field.set_value(hue).unwrap();
//!         }
//!     }
//!
//!     /// A part's change handler.
//!     fn changed(&mut self, part: Part, hue: f64) {
//!         self.picker.set_channel(Channel::Hue, hue);
//!         self.show(Some(part));
//!     }
//!
//!     /// A part's commit handler. No gesture is left to interrupt, so every part shows the color.
//!     fn committed(&mut self) {
//!         if let Some(value) = self.picker.settle() {
//!             self.saved = value.hex();
//!         }
//!         self.show(None);
//!     }
//! }
//!
//! let grid = Channel::Hue.grid(Space::Hsv).unwrap();
//! let track = slider::Grid::new(grid.min(), grid.max(), grid.step()).unwrap();
//! let picker = ColorPicker::new(Space::Hsv, Color::parse("#bf8040").unwrap());
//! let mut app = App {
//!     picker,
//!     slider: Slider::new(track, [30.0]).unwrap(),
//!     field: NumberInput::new(grid, Separators::new('.', None).unwrap(), 30.0).unwrap(),
//!     saved: picker.value().hex(),
//! };
//!
//! // Typing 210 changes the hue at each digit. The field keeps its text, and the slider follows.
//! for text in ["2", "21", "210"] {
//!     let hue = app.field.on_text(text).changed.unwrap();
//!     app.changed(Part::HueField, hue);
//!     assert_eq!(app.field.text(), text);
//!     assert_eq!(app.slider.values(), [hue]);
//! }
//! app.field.on_blur();
//! app.committed();
//! assert_eq!(app.saved, "#4080bf");
//! assert_eq!(app.picker.words(Channel::Hue).unwrap(), "210 degrees");
//! ```
//!
//! Text typed in the text field and not taken yet counts as a change too. A press on a `Slider`
//! takes the field's focus before it moves anything, so the app has read the text by then. A press
//! on an `Area` moves the color first, and a screen reader's step on any part moves no focus. So
//! read the text at the start of every other part's change, or that change writes over it.
//!
//! The gallery's story, `gallery/src/stories/color_picker.rs`, is a whole picker connected this
//! way.
//!
//! # Where this differs from vercel-labs/ui
//!
//! - Parts. vercel's `colorPicker` wires its own area, sliders, inputs and swatches. Here the app
//!   connects the widgets above.
//! - Gamut. vercel can also limit the value to Display P3, or not at all. Here it fits sRGB.
//!   [`crate::color`] says how fitting differs.
//! - The value. vercel's is text in a format, `hex` for HSV and the space's own CSS for the
//!   others, and a change that writes the same text is no change. Here it is a [`Color`], which
//!   the app writes as it likes. [`ColorPicker::settle`] reports any change to the coordinates,
//!   such as a hue moved on a gray, whose hex stays the same.
//! - Reading a channel. [`ColorPicker::channel`] gives the nearest value on the channel's grid, as
//!   the parts show it. vercel's gives four decimals.
//! - Small differences. A part that writes the value it already shows changes nothing, and one
//!   that goes back to what it showed before a gesture, as on Escape, puts back the exact
//!   coordinate. vercel moves the coordinate onto the grid.
//! - Picking the same color. [`ColorPicker::pick`] ignores a color whose 8-bit red, green, blue
//!   and opacity the value has already. So Enter in an untouched hex field keeps the hue of a
//!   gray. vercel reads the color anew, and the hue goes to 0.
//! - Left out: the eye dropper, which needs the browser, read-only and disabled states, which the
//!   widgets hold, forms, and the CSS gradients that draw the tracks.

use crate::color::{Color, Space, decimal};
use crate::number::Grid;

/// One number of a color that a part of the picker edits, in the units people read it in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Channel {
    /// HSV's, HSL's and OKLCH's, from 0 to 360 degrees. OKLCH's wheel differs from the others'.
    Hue,
    /// HSV's and HSL's, in percent.
    Saturation,
    /// HSV's, in percent.
    Brightness,
    /// HSL's and OKLCH's, in percent.
    Lightness,
    /// OKLCH's, from 0 to 0.4.
    Chroma,
    /// sRGB's, from 0 to 255.
    Red,
    /// sRGB's, from 0 to 255.
    Green,
    /// sRGB's, from 0 to 255.
    Blue,
    /// The opacity, in percent. Every space has it.
    Alpha,
}

/// Where a channel sits in a space: its place among the coordinates and the opacity, the range
/// people read, what that range is times the coordinate, and what words follow the number.
struct Spec {
    at: usize,
    max: f64,
    step: f64,
    scale: f64,
    unit: &'static str,
}

impl Spec {
    const fn new(at: usize, max: f64, step: f64, scale: f64, unit: &'static str) -> Self {
        Spec {
            at,
            max,
            step,
            scale,
            unit,
        }
    }

    fn grid(&self) -> Grid {
        Grid::new(0.0, self.max, self.step).expect("every channel's range is a grid")
    }

    fn read(&self, color: Color) -> f64 {
        self.grid().snap(numbers(color)[self.at] * self.scale)
    }
}

impl Channel {
    /// The values the channel takes in `space`, from 0 up. `None` when the space lacks it.
    pub fn grid(self, space: Space) -> Option<Grid> {
        self.spec(space).map(|spec| spec.grid())
    }

    /// The channel's name in English, such as "Hue".
    pub fn label(self) -> &'static str {
        match self {
            Channel::Hue => "Hue",
            Channel::Saturation => "Saturation",
            Channel::Brightness => "Brightness",
            Channel::Lightness => "Lightness",
            Channel::Chroma => "Chroma",
            Channel::Red => "Red",
            Channel::Green => "Green",
            Channel::Blue => "Blue",
            Channel::Alpha => "Alpha",
        }
    }

    fn spec(self, space: Space) -> Option<Spec> {
        const DEGREES: &str = " degrees";
        Some(match (space, self) {
            (_, Channel::Alpha) => Spec::new(3, 100.0, 1.0, 100.0, "%"),
            (Space::Hsv | Space::Hsl, Channel::Hue) => Spec::new(0, 360.0, 1.0, 1.0, DEGREES),
            (Space::Hsv | Space::Hsl, Channel::Saturation) => Spec::new(1, 100.0, 1.0, 1.0, "%"),
            (Space::Hsv, Channel::Brightness) => Spec::new(2, 100.0, 1.0, 1.0, "%"),
            (Space::Hsl, Channel::Lightness) => Spec::new(2, 100.0, 1.0, 1.0, "%"),
            (Space::Srgb, Channel::Red) => Spec::new(0, 255.0, 1.0, 255.0, ""),
            (Space::Srgb, Channel::Green) => Spec::new(1, 255.0, 1.0, 255.0, ""),
            (Space::Srgb, Channel::Blue) => Spec::new(2, 255.0, 1.0, 255.0, ""),
            (Space::Oklch, Channel::Lightness) => Spec::new(0, 100.0, 0.1, 100.0, "%"),
            (Space::Oklch, Channel::Chroma) => Spec::new(1, 0.4, 0.001, 1.0, ""),
            (Space::Oklch, Channel::Hue) => Spec::new(2, 360.0, 1.0, 1.0, DEGREES),
            _ => return None,
        })
    }
}

impl Space {
    /// The space's three channels, in the order of [`Color::coords`]. [`Channel::Alpha`] comes on
    /// top of them.
    pub fn channels(self) -> [Channel; 3] {
        match self {
            Space::Hsv => [Channel::Hue, Channel::Saturation, Channel::Brightness],
            Space::Hsl => [Channel::Hue, Channel::Saturation, Channel::Lightness],
            Space::Srgb => [Channel::Red, Channel::Green, Channel::Blue],
            Space::Oklch => [Channel::Lightness, Channel::Chroma, Channel::Hue],
        }
    }
}

/// The color a picker's parts edit, and the one it had when the last gesture ended.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorPicker {
    color: Color,
    committed: Color,
}

impl ColorPicker {
    /// A picker that edits in `space` and starts on `value`, fitted to sRGB.
    pub fn new(space: Space, value: Color) -> Self {
        let color = held(value, space);
        ColorPicker {
            color,
            committed: color,
        }
    }

    /// The color the parts show, in the picker's space. In OKLCH it can lie outside sRGB until
    /// [`ColorPicker::settle`].
    pub fn color(&self) -> Color {
        self.color
    }

    /// The color to save and to paint: [`ColorPicker::color`], fitted to sRGB.
    pub fn value(&self) -> Color {
        self.color.fit_srgb()
    }

    /// The channel's value in the units people read, the nearest on [`Channel::grid`]. `None`
    /// when the picker's space lacks the channel.
    pub fn channel(&self, channel: Channel) -> Option<f64> {
        let spec = channel.spec(self.color.space())?;
        Some(spec.read(self.color))
    }

    /// The channel's value as a screen reader says it in English: "210 degrees", "60%" or "59".
    /// `None` when the picker's space lacks the channel.
    pub fn words(&self, channel: Channel) -> Option<String> {
        let spec = channel.spec(self.color.space())?;
        let number = decimal(spec.read(self.color), spec.grid().decimals());
        Some(number + spec.unit)
    }

    /// A part moved a channel to `to`, in the units people read, which lands on the nearest value
    /// of [`Channel::grid`]. The other channels stay. Returns whether the color changed. It
    /// doesn't for the value the channel shows already, for NaN and for a channel the picker's
    /// space lacks.
    pub fn set_channel(&mut self, channel: Channel, to: f64) -> bool {
        let Some(spec) = channel.spec(self.color.space()) else {
            return false;
        };
        let to = spec.grid().snap(to);
        if to.is_nan() || to == spec.read(self.color) {
            return false;
        }
        // Back where the gesture began, as after Escape, the exact coordinate comes back too.
        let coordinate = match to == spec.read(self.committed) {
            true => numbers(self.committed)[spec.at],
            false => to / spec.scale,
        };
        let mut next = numbers(self.color);
        next[spec.at] = coordinate;
        self.color = from_numbers(self.color.space(), next);
        true
    }

    /// The user picked a whole color, with a swatch or as text, and it is fitted to sRGB. Returns
    /// whether the color changed. It doesn't for one that reads the same as the value in 8 bits a
    /// channel, so a gray keeps the hue the parts show. A pick is a gesture of its own, so
    /// [`ColorPicker::settle`] follows it.
    pub fn pick(&mut self, color: Color) -> bool {
        let fitted = color.fit_srgb();
        if fitted.rgba8() == self.value().rgba8() {
            return false;
        }
        self.color = held(fitted, self.color.space());
        true
    }

    /// A gesture ended: a drag was released, a key came up, or a field was left. The color moves
    /// into sRGB, where the parts then show it. `Some` with the value to save when it changed
    /// since the last call.
    pub fn settle(&mut self) -> Option<Color> {
        self.color = self.value();
        let changed = self.color != self.committed;
        self.committed = self.color;
        changed.then_some(self.color)
    }

    /// The app sets the value, fitted to sRGB, and [`ColorPicker::settle`] doesn't report it. A
    /// value that reads the same as the picker's own in 8 bits a channel changes nothing. So an
    /// app can pass back the hex the picker shows now, and a gesture goes on with its hue. An
    /// older hex replaces the color, so don't pass back one that was saved before the gesture.
    pub fn set_value(&mut self, value: Color) {
        if self.pick(value) {
            self.committed = self.color;
        }
    }

    /// The picker edits in `space` from now on, on the same color. A gray keeps its hue between
    /// HSV and HSL only, as [`Color::to`] says. Setting the space it has already does nothing.
    pub fn set_space(&mut self, space: Space) {
        if space == self.color.space() {
            return;
        }
        self.color = held(self.color, space);
        self.committed = held(self.committed, space);
    }

    /// The first of `swatches` that looks like the value, in whatever space each is written:
    /// within 0.002 of it in [`Color::distance`], and within 0.005 in opacity.
    pub fn selected(&self, swatches: &[Color]) -> Option<usize> {
        let value = self.value();
        swatches.iter().position(|swatch| {
            swatch.fit_srgb().distance(value) < 0.002
                && (swatch.alpha() - value.alpha()).abs() < 0.005
        })
    }
}

/// `color` in `space`, inside sRGB and with each number inside its channel's range.
fn held(color: Color, space: Space) -> Color {
    let mut numbers = numbers(color.fit_srgb().to(space));
    for channel in space.channels() {
        if let Some(spec) = channel.spec(space) {
            numbers[spec.at] = numbers[spec.at].clamp(0.0, spec.max / spec.scale);
        }
    }
    from_numbers(space, numbers)
}

/// The three coordinates, then the opacity.
fn numbers(color: Color) -> [f64; 4] {
    let [a, b, c] = color.coords();
    [a, b, c, color.alpha()]
}

fn from_numbers(space: Space, [a, b, c, alpha]: [f64; 4]) -> Color {
    Color::new(space, [a, b, c], alpha).expect("a color's numbers and a grid's are finite")
}
