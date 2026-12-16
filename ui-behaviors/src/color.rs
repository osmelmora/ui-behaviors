//! Colors as plain values, for color pickers: a [`Color`] in one of four [`Space`]s, read from CSS
//! text ([`Color::parse`]), converted ([`Color::to`]), fitted to what a screen shows
//! ([`Color::fit_srgb`]), written as hex or CSS, and put in words a screen reader says
//! ([`Color::describe`]). [`crate::color_picker`] edits one.
//!
//! HSV is the square and the hue strip people know from pickers. sRGB is red, green and blue, and
//! hex. HSL is what people paste. OKLCH has a lightness that looks even from hue to hue, and can
//! hold colors no sRGB screen shows.
//!
//! A gray has no hue of its own. Converted from red, green and blue it gets a hue of 0. HSV and
//! HSL share their hue, so a gray keeps it between those two.
//!
//! # Example
//!
//! ```
//! use ui_behaviors::color::{Color, Space};
//!
//! let blue = Color::parse("hsl(217 91% 60%)").unwrap();
//! assert_eq!(blue.hex(), "#3c83f6");
//! assert_eq!(blue.describe().to_string(), "blue");
//!
//! // More chroma than a screen can show: the lightness and the hue stay, and the chroma drops.
//! let wide = Color::parse("oklch(70% 0.4 150)").unwrap();
//! assert!(!wide.fits_srgb());
//! let shown = wide.fit_srgb();
//! assert!(shown.fits_srgb() && shown.coords()[1] < 0.25);
//! assert_eq!(Color::parse("red").unwrap().to(Space::Hsv).coords(), [0.0, 100.0, 100.0]);
//! ```
//!
//! # Where this differs from vercel-labs/ui
//!
//! - Spaces. vercel also has Display P3, linear sRGB, Lab, LCH, HWB, Oklab and XYZ. Here
//!   [`Color::parse`] refuses `lab()`, `lch()`, `hwb()` and `color()`, reads `oklab()` into
//!   [`Space::Oklch`], and sRGB is the one gamut to fit.
//! - Missing channels. vercel keeps CSS's `none`, and gives a gray no hue. Here `none` reads as 0,
//!   and a gray's hue is 0.
//! - Fitting. [`Color::fit_srgb`] lowers the chroma alone. vercel maps a color as CSS Color 4
//!   does, which clips red, green and blue once the clipped color looks the same. That keeps a
//!   little more chroma, and moves the lightness and the hue a little. At the edge of sRGB near
//!   red, a hue moved from 30 to 31 comes back as 30.2, so a slider's thumb would return to where
//!   it was.
//! - Hues of grays. A gray keeps its hue between HSV and HSL, and an OKLCH color fitted to white,
//!   black or gray keeps it too. vercel drops it.
//! - Limits. [`Color::new`] wraps a hue into 0 to 360, clamps an opacity to 0 to 1, and keeps each
//!   coordinate within a million of 0, so no conversion overflows. A number that overflows an
//!   `f64`, such as `1e999`, makes a color unreadable where CSS sets no limit on it. vercel keeps
//!   an infinity there.
//! - Text. CSS text may hold line breaks, as CSS allows. vercel refuses them.
//! - Words. [`Description`] holds the parts of what vercel's `describeColor` says in English, for
//!   the app to translate.
//! - Left out, since no picker part needs them: mixing, contrast, a choice of format and of
//!   precision.

use std::f64::consts::PI;
use std::fmt;

type Coords = [f64; 3];
type Matrix = [Coords; 3];

/// What a [`Color`]'s three coordinates mean.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Space {
    /// Hue from 0 to 360, then saturation and brightness from 0 to 100. Also called HSB.
    Hsv,
    /// Hue from 0 to 360, then saturation and lightness from 0 to 100.
    Hsl,
    /// Red, green and blue, each from 0 to 1.
    Srgb,
    /// Lightness from 0 to 1, chroma from 0 to about 0.4, then hue from 0 to 360.
    Oklch,
}

impl Space {
    fn hue_at(self) -> Option<usize> {
        match self {
            Space::Hsv | Space::Hsl => Some(0),
            Space::Oklch => Some(2),
            Space::Srgb => None,
        }
    }
}

/// Three finite coordinates in a [`Space`], and an opacity from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    space: Space,
    coords: Coords,
    alpha: f64,
}

/// No color a screen shows comes near it, and cubing it stays far from overflow.
const FARTHEST: f64 = 1e6;

fn within_reach(coordinate: f64) -> f64 {
    coordinate.clamp(-FARTHEST, FARTHEST)
}

/// How far past an edge still counts as inside, so a color that comes back from another space
/// doesn't fall out of sRGB.
const EDGE: f64 = 0.000_075;

/// Below these, a hue no longer shows.
const GRAY_CHROMA: f64 = 0.000_004;
const GRAY_SPREAD: f64 = 1e-7;

impl Color {
    /// The color at `coords` in `space`, as opaque as `alpha` says from 0 to 1. `None` when a
    /// number isn't finite.
    ///
    /// A hue outside 0 to 360 wraps into it, and 360 stays 360, so a slider can rest at its end.
    /// An opacity outside 0 to 1 takes the nearer end, and an OKLCH chroma under 0 is 0, as in
    /// CSS. Other coordinates stay as given, even past what a screen shows, up to a million
    /// either way.
    pub fn new(space: Space, coords: [f64; 3], alpha: f64) -> Option<Color> {
        if !alpha.is_finite() || !coords.iter().all(|n| n.is_finite()) {
            return None;
        }
        let mut coords = coords;
        if let Some(hue) = space.hue_at().map(|at| &mut coords[at])
            && !(0.0..=360.0).contains(hue)
        {
            *hue = hue.rem_euclid(360.0);
        }
        if space == Space::Oklch {
            coords[1] = coords[1].max(0.0);
        }
        Some(Color {
            space,
            coords: coords.map(within_reach),
            alpha: alpha.clamp(0.0, 1.0),
        })
    }

    /// Reads CSS text, in any case and with white space around it: hex with 3, 4, 6 or 8 digits,
    /// one of the 148 named colors, `transparent`, and `rgb()`, `hsl()`, `oklab()` and `oklch()`,
    /// the first two with commas too. The color stays in the space the text names, with `oklab()`
    /// in [`Space::Oklch`]. `None` for any other text.
    ///
    /// A number past what its place allows takes the nearest one, as CSS clamps it, and `none`
    /// reads as 0. The time grows with the text's length and no faster.
    ///
    /// It also takes some text that CSS refuses: numbers and percentages mixed between commas, as
    /// in `rgb(255, 0%, 0)`, plain numbers for the percentages of an `hsl()` with commas, and a
    /// number that ends in its point, as in `255.`.
    pub fn parse(text: &str) -> Option<Color> {
        let text = text.trim().to_ascii_lowercase();
        if let Some(digits) = text.strip_prefix('#') {
            return hex_color(digits);
        }
        if let Some((name, rest)) = text.split_once('(') {
            return function_color(name, rest.strip_suffix(')')?);
        }
        if text == "transparent" {
            return Color::new(Space::Srgb, [0.0; 3], 0.0);
        }
        if text.is_empty() || !text.bytes().all(|b| b.is_ascii_lowercase()) {
            return None;
        }
        NAMED
            .split(' ')
            .find_map(|entry| entry.strip_prefix(text.as_str())?.strip_prefix(':'))
            .and_then(hex_color)
    }

    /// What the coordinates mean.
    pub fn space(self) -> Space {
        self.space
    }

    /// The three coordinates, in the order and the ranges [`Space`] gives.
    pub fn coords(self) -> [f64; 3] {
        self.coords
    }

    /// How opaque the color is, from 0 to 1.
    pub fn alpha(self) -> f64 {
        self.alpha
    }

    /// The same color in another space. A gray gets a hue of 0, except between HSV and HSL, where
    /// it keeps its own. A color outside sRGB stays outside.
    pub fn to(self, space: Space) -> Color {
        if self.space == space {
            return self;
        }
        let coords = match space {
            Space::Srgb => self.srgb(),
            Space::Hsv => srgb_to_hsv(self.srgb()),
            Space::Hsl => srgb_to_hsl(self.srgb()),
            Space::Oklch => oklab_to_oklch(self.oklab()),
        };
        let mut converted = Color {
            space,
            coords: coords.map(within_reach),
            ..self
        };
        let same_wheel = matches!(self.space, Space::Hsv | Space::Hsl)
            && matches!(space, Space::Hsv | Space::Hsl);
        if same_wheel && converted.coords[1] == 0.0 {
            converted.coords[0] = self.coords[0];
        }
        converted
    }

    /// Whether red, green and blue each lie between 0 and 1, so any screen shows the color.
    pub fn fits_srgb(self) -> bool {
        self.srgb().iter().all(|n| (-EDGE..=1.0 + EDGE).contains(n))
    }

    /// The color with its lightness and hue kept and its OKLCH chroma lowered until sRGB holds it,
    /// in the color's own space. A color that fits stays as it is. One as light as white or
    /// lighter becomes white, and one as dark as black or darker becomes black, with no chroma.
    ///
    /// Near pure blue, sRGB has a gap along the chroma: some chromas fit, higher ones don't, and
    /// still higher ones do again. Fitting stops before the gap, so a color past the edge there
    /// comes out less vivid than sRGB allows, with a chroma of 0.27 where `blue` has 0.31.
    pub fn fit_srgb(self) -> Color {
        let [lightness, chroma, hue] = self.to(Space::Oklch).coords;
        let black_or_white = lightness <= 0.0 || lightness >= 1.0;
        if self.fits_srgb() && !(self.space == Space::Oklch && black_or_white) {
            return self;
        }
        let chroma = if black_or_white { 0.0 } else { chroma };
        let at = |chroma: f64| Color {
            space: Space::Oklch,
            coords: [lightness.clamp(0.0, 1.0), chroma, hue],
            ..self
        };
        let (mut fits, mut too_much) = (0.0, chroma);
        while too_much - fits > 1e-6 {
            let middle = (fits + too_much) / 2.0;
            match at(middle).fits_srgb() {
                true => fits = middle,
                false => too_much = middle,
            }
        }
        at(fits).to(self.space)
    }

    /// How different two colors look: the distance between them in Oklab. Most people notice
    /// about 0.02, and black and white are 1 apart. Opacity doesn't count.
    pub fn distance(self, other: Color) -> f64 {
        let ([l1, a1, b1], [l2, a2, b2]) = (self.oklab(), other.oklab());
        (l1 - l2).hypot(a1 - a2).hypot(b1 - b2)
    }

    /// Red, green, blue and opacity from 0 to 255. A color outside sRGB is clipped, so call
    /// [`Color::fit_srgb`] first to keep its lightness and hue.
    pub fn rgba8(self) -> [u8; 4] {
        let [red, green, blue] = self.srgb();
        [red, green, blue, self.alpha].map(|n| (n * 255.0).round() as u8)
    }

    /// The color as `#rrggbb`, or as `#rrggbbaa` below full opacity, clipped as
    /// [`Color::rgba8`] clips it.
    pub fn hex(self) -> String {
        let [red, green, blue, alpha] = self.rgba8();
        let opaque = format!("#{red:02x}{green:02x}{blue:02x}");
        match self.alpha < 1.0 {
            true => format!("{opaque}{alpha:02x}"),
            false => opaque,
        }
    }

    /// The color as CSS in its own space, as in `rgb(59 130 246)`, `hsl(217.22 91.22% 59.8%)` or
    /// `oklch(0.6231 0.188 259.81 / 0.5)`. CSS has no HSV, so that writes `hsl()`. `rgb()` and
    /// `hsl()` hold sRGB colors only, and clip any other. The numbers are rounded, so an
    /// `oklch()` reads back with red, green and blue within 1 of 255. [`Color::hex`] reads back
    /// exactly.
    pub fn css(self) -> String {
        let (name, [a, b, c]) = match self.space {
            Space::Srgb => {
                let byte = |n: f64| decimal(n.clamp(0.0, 1.0) * 255.0, 2);
                ("rgb", self.coords.map(byte))
            }
            Space::Hsv | Space::Hsl => {
                let [hue, saturation, lightness] = self.to(Space::Hsl).coords;
                let percent = |n: f64| decimal(n.clamp(0.0, 100.0), 2) + "%";
                let hue = decimal(hue, 2);
                ("hsl", [hue, percent(saturation), percent(lightness)])
            }
            Space::Oklch => {
                let [lightness, chroma, hue] = self.coords;
                let text = [decimal(lightness, 4), decimal(chroma, 4), decimal(hue, 2)];
                ("oklch", text)
            }
        };
        match self.alpha < 1.0 {
            true => format!("{name}({a} {b} {c} / {})", decimal(self.alpha, 4)),
            false => format!("{name}({a} {b} {c})"),
        }
    }

    /// What a screen reader hears for the color, such as "dark vivid blue", with vercel's limits
    /// between the words.
    pub fn describe(self) -> Description {
        if self.alpha == 0.0 {
            return Description::Transparent;
        }
        let shade = Shade::of(self.to(Space::Oklch).coords);
        match self.alpha < 1.0 {
            true => Description::Translucent {
                shade,
                percent: (self.alpha * 100.0).round() as u8,
            },
            false => Description::Opaque(shade),
        }
    }

    fn srgb(self) -> Coords {
        match self.space {
            Space::Srgb => self.coords,
            Space::Hsv => hsv_to_srgb(self.coords),
            Space::Hsl => hsl_to_srgb(self.coords),
            Space::Oklch => oklab_to_srgb(oklch_to_oklab(self.coords)),
        }
    }

    fn oklab(self) -> Coords {
        match self.space {
            Space::Oklch => oklch_to_oklab(self.coords),
            _ => srgb_to_oklab(self.srgb()),
        }
    }
}

/// What a screen reader hears for a color ([`Color::describe`]), as parts an app can translate.
/// `Display` writes vercel's English, such as "dark vivid blue" or "light gray, 50% opaque".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Description {
    /// Nothing of the color shows.
    Transparent,
    /// All of it does.
    Opaque(Shade),
    /// What lies behind shows through.
    Translucent {
        /// The color without its opacity.
        shade: Shade,
        /// How opaque it is, rounded to a whole number from 0 to 100.
        percent: u8,
    },
}

/// A color's look in words, without its opacity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shade {
    /// The darkest grays.
    Black,
    /// The lightest grays.
    White,
    /// A color without a hue to see.
    Gray(Tone),
    /// Any other color.
    Hue {
        /// How light it is.
        tone: Tone,
        /// How colorful it is.
        strength: Strength,
        /// Where it is on the hue wheel.
        name: HueName,
    },
}

/// How light a color is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tone {
    /// "dark".
    Dark,
    /// Between the two, which vercel's English leaves out.
    Plain,
    /// "light".
    Light,
}

/// How colorful a color is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Strength {
    /// "grayish".
    Grayish,
    /// Between the two, which vercel's English leaves out.
    Plain,
    /// "vivid".
    Vivid,
}

/// The hues a color can be named by, each a part of OKLCH's wheel up to the degree the next one
/// starts at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HueName {
    /// From 350 degrees round to 20.
    Pink,
    /// From 20 to 45.
    Red,
    /// From 45 to 70.
    Orange,
    /// From 70 to 110.
    Yellow,
    /// From 110 to 135.
    Lime,
    /// From 135 to 170.
    Green,
    /// From 170 to 215.
    Cyan,
    /// From 215 to 270.
    Blue,
    /// From 270 to 320.
    Purple,
    /// From 320 to 350.
    Magenta,
}

impl Shade {
    fn of([lightness, chroma, hue]: Coords) -> Shade {
        let tone = match lightness {
            l if l < 0.45 => Tone::Dark,
            l if l > 0.82 => Tone::Light,
            _ => Tone::Plain,
        };
        let strength = match chroma {
            c if c < 0.02 => {
                return match lightness {
                    l if l < 0.15 => Shade::Black,
                    l if l > 0.97 => Shade::White,
                    _ => Shade::Gray(tone),
                };
            }
            c if c < 0.08 => Strength::Grayish,
            c if c > 0.2 => Strength::Vivid,
            _ => Strength::Plain,
        };
        let name = match hue {
            h if h < 20.0 => HueName::Pink,
            h if h < 45.0 => HueName::Red,
            h if h < 70.0 => HueName::Orange,
            h if h < 110.0 => HueName::Yellow,
            h if h < 135.0 => HueName::Lime,
            h if h < 170.0 => HueName::Green,
            h if h < 215.0 => HueName::Cyan,
            h if h < 270.0 => HueName::Blue,
            h if h < 320.0 => HueName::Purple,
            h if h < 350.0 => HueName::Magenta,
            _ => HueName::Pink,
        };
        Shade::Hue {
            tone,
            strength,
            name,
        }
    }
}

impl fmt::Display for Description {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Description::Transparent => f.write_str("transparent"),
            Description::Opaque(shade) => write!(f, "{shade}"),
            Description::Translucent { shade, percent } => write!(f, "{shade}, {percent}% opaque"),
        }
    }
}

impl fmt::Display for Shade {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let light = |tone: &Tone| match tone {
            Tone::Dark => "dark ",
            Tone::Plain => "",
            Tone::Light => "light ",
        };
        match self {
            Shade::Black => f.write_str("black"),
            Shade::White => f.write_str("white"),
            Shade::Gray(tone) => write!(f, "{}gray", light(tone)),
            Shade::Hue {
                tone,
                strength,
                name,
            } => {
                let strength = match strength {
                    Strength::Grayish => "grayish ",
                    Strength::Plain => "",
                    Strength::Vivid => "vivid ",
                };
                let name = match name {
                    HueName::Pink => "pink",
                    HueName::Red => "red",
                    HueName::Orange => "orange",
                    HueName::Yellow => "yellow",
                    HueName::Lime => "lime",
                    HueName::Green => "green",
                    HueName::Cyan => "cyan",
                    HueName::Blue => "blue",
                    HueName::Purple => "purple",
                    HueName::Magenta => "magenta",
                };
                write!(f, "{}{strength}{name}", light(tone))
            }
        }
    }
}

/// `value` rounded to at most `places` decimals, without trailing zeros or a minus on a zero.
pub(crate) fn decimal(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    let text = match text.contains('.') {
        true => text.trim_end_matches('0').trim_end_matches('.'),
        false => &text,
    };
    if text == "-0" { "0" } else { text }.to_owned()
}

fn hex_color(digits: &str) -> Option<Color> {
    if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |at: usize| {
        let byte = match digits.len() {
            3 | 4 => u8::from_str_radix(digits.get(at..=at)?, 16).ok()? * 0x11,
            6 | 8 => u8::from_str_radix(digits.get(2 * at..2 * at + 2)?, 16).ok()?,
            _ => return None,
        };
        Some(f64::from(byte) / 255.0)
    };
    let coords = [channel(0)?, channel(1)?, channel(2)?];
    Color::new(Space::Srgb, coords, channel(3).unwrap_or(1.0))
}

/// What a plain number and 100% stand for in one place of a CSS color function, and the limits CSS
/// clamps the result to.
#[derive(Clone, Copy)]
enum Place {
    Hue,
    Number {
        one: f64,
        percent: f64,
        min: f64,
        max: f64,
    },
}

const fn number(one: f64, percent: f64, min: f64, max: f64) -> Place {
    Place::Number {
        one,
        percent,
        min,
        max,
    }
}

impl Place {
    fn read(self, text: &str) -> Option<f64> {
        if text == "none" {
            return Some(0.0);
        }
        let end = text.rfind(|c: char| c.is_ascii_digit() || c == '.')? + 1;
        let (digits, unit) = text.split_at(end);
        let value: f64 = digits.parse().ok()?;
        match self {
            Place::Hue => {
                let degrees = match unit {
                    "" | "deg" => 1.0,
                    "grad" => 0.9,
                    "rad" => 180.0 / PI,
                    "turn" => 360.0,
                    _ => return None,
                };
                Some(value * degrees % 360.0)
            }
            Place::Number {
                one,
                percent,
                min,
                max,
            } => {
                let number = match unit {
                    "" => value * one,
                    "%" => value / 100.0 * percent,
                    _ => return None,
                };
                Some(number.clamp(min, max))
            }
        }
    }
}

fn function_color(name: &str, body: &str) -> Option<Color> {
    const ANY: f64 = f64::INFINITY;
    const ALPHA: Place = number(1.0, 1.0, 0.0, 1.0);
    const BYTE: Place = number(1.0 / 255.0, 1.0, 0.0, 1.0);
    const AXIS: Place = number(1.0, 0.4, -ANY, ANY);
    let places = match name {
        "rgb" | "rgba" => [BYTE; 3],
        "hsl" | "hsla" => [
            Place::Hue,
            number(1.0, 100.0, 0.0, ANY),
            number(1.0, 100.0, -ANY, ANY),
        ],
        "oklab" => [ALPHA, AXIS, AXIS],
        "oklch" => [ALPHA, number(1.0, 0.4, 0.0, ANY), Place::Hue],
        _ => return None,
    };
    let commas = body.contains(',');
    let (texts, alpha): (Vec<&str>, _) = if commas {
        let mut texts: Vec<&str> = body.split(',').map(str::trim).collect();
        if name.starts_with("ok") || texts.contains(&"none") {
            return None;
        }
        let alpha = (texts.len() == 4).then(|| texts.pop()).flatten();
        (texts, alpha)
    } else {
        let (coords, alpha) = match body.split_once('/') {
            Some((coords, alpha)) => (coords, Some(alpha.trim())),
            None => (body, None),
        };
        (coords.split_whitespace().collect(), alpha)
    };
    let [first, second, third] = texts[..] else {
        return None;
    };
    let alpha = alpha.map_or(Some(1.0), |text| ALPHA.read(text))?;
    let [a, b, c] = places;
    let coords = [a.read(first)?, b.read(second)?, c.read(third)?];
    match name {
        "rgb" | "rgba" => Color::new(Space::Srgb, coords, alpha),
        "hsl" | "hsla" => Color::new(Space::Hsl, coords, alpha),
        "oklab" => Color::new(Space::Oklch, oklab_to_oklch(coords), alpha),
        _ => Color::new(Space::Oklch, coords, alpha),
    }
}

// The matrices are CSS Color 4's, as vercel has them.

const LINEAR_SRGB_TO_XYZ: Matrix = [
    [
        506_752.0 / 1_228_815.0,
        87_881.0 / 245_763.0,
        12_673.0 / 70_218.0,
    ],
    [
        87_098.0 / 409_605.0,
        175_762.0 / 245_763.0,
        12_673.0 / 175_545.0,
    ],
    [
        7_918.0 / 409_605.0,
        87_881.0 / 737_289.0,
        1_001_167.0 / 1_053_270.0,
    ],
];

const XYZ_TO_LINEAR_SRGB: Matrix = [
    [12_831.0 / 3_959.0, -329.0 / 214.0, -1_974.0 / 3_959.0],
    [
        -851_781.0 / 878_810.0,
        1_648_619.0 / 878_810.0,
        36_519.0 / 878_810.0,
    ],
    [705.0 / 12_673.0, -2_585.0 / 12_673.0, 705.0 / 667.0],
];

const XYZ_TO_LMS: Matrix = [
    [0.819022437996703, 0.3619062600528904, -0.1288737815209879],
    [0.0329836539323885, 0.9292868615863434, 0.0361446663506424],
    [0.0481771893596242, 0.2642395317527308, 0.6335478284694309],
];

const LMS_TO_XYZ: Matrix = [
    [1.2268798758459243, -0.5578149944602171, 0.2813910456659647],
    [-0.0405757452148008, 1.112286803280317, -0.0717110580655164],
    [-0.0763729366746601, -0.4214933324022432, 1.5869240198367816],
];

const LMS_TO_OKLAB: Matrix = [
    [0.210454268309314, 0.7936177747023054, -0.0040720430116193],
    [1.9779985324311684, -2.42859224204858, 0.450593709617411],
    [0.0259040424655478, 0.7827717124575296, -0.8086757548750474],
];

const OKLAB_TO_LMS: Matrix = [
    [1.0, 0.3963377773761749, 0.2158037573099136],
    [1.0, -0.1055613458156586, -0.0638541728258133],
    [1.0, -0.0894841775298119, -1.2914855480194092],
];

fn multiply(matrix: &Matrix, [x, y, z]: Coords) -> Coords {
    matrix.map(|[a, b, c]| a * x + b * y + c * z)
}

fn srgb_to_oklab(rgb: Coords) -> Coords {
    let linear = rgb.map(|n| match n.abs() {
        size if size <= 0.04045 => n / 12.92,
        size => ((size + 0.055) / 1.055).powf(2.4).copysign(n),
    });
    let xyz = multiply(&LINEAR_SRGB_TO_XYZ, linear);
    multiply(&LMS_TO_OKLAB, multiply(&XYZ_TO_LMS, xyz).map(f64::cbrt))
}

fn oklab_to_srgb(lab: Coords) -> Coords {
    let lms = multiply(&OKLAB_TO_LMS, lab).map(|n| n * n * n);
    let linear = multiply(&XYZ_TO_LINEAR_SRGB, multiply(&LMS_TO_XYZ, lms));
    linear.map(|n| match n.abs() {
        size if size > 0.0031308 => (1.055 * size.powf(1.0 / 2.4) - 0.055).copysign(n),
        _ => n * 12.92,
    })
}

fn oklab_to_oklch([lightness, a, b]: Coords) -> Coords {
    let chroma = a.hypot(b);
    let hue = match chroma < GRAY_CHROMA {
        true => 0.0,
        false => wheel(b.atan2(a).to_degrees()),
    };
    [lightness, chroma, hue]
}

fn oklch_to_oklab([lightness, chroma, hue]: Coords) -> Coords {
    let (sin, cos) = hue.to_radians().sin_cos();
    [lightness, chroma * cos, chroma * sin]
}

/// `degrees` from 0 up to but not 360, which the remainder of a tiny negative number rounds to.
fn wheel(degrees: f64) -> f64 {
    let hue = degrees.rem_euclid(360.0);
    if hue < 360.0 { hue } else { 0.0 }
}

/// The hue, the highest of the three and how far apart the highest and the lowest are. The hue is
/// `None` for a gray.
fn hue_of([red, green, blue]: Coords) -> (Option<f64>, f64, f64) {
    let max = red.max(green).max(blue);
    let spread = max - red.min(green).min(blue);
    let hue = if spread < GRAY_SPREAD {
        None
    } else if max == red {
        Some(60.0 * ((green - blue) / spread))
    } else if max == green {
        Some(60.0 * ((blue - red) / spread + 2.0))
    } else {
        Some(60.0 * ((red - green) / spread + 4.0))
    };
    (hue.map(wheel), max, spread)
}

fn srgb_to_hsv(rgb: Coords) -> Coords {
    match hue_of(rgb) {
        (Some(hue), max, spread) if max != 0.0 => [hue, spread / max * 100.0, max * 100.0],
        (hue, max, _) => [hue.unwrap_or(0.0), 0.0, max * 100.0],
    }
}

fn hsv_to_srgb([hue, saturation, brightness]: Coords) -> Coords {
    let (s, v) = (saturation / 100.0, brightness / 100.0);
    [5.0, 3.0, 1.0].map(|n| {
        let k = (n + hue / 60.0).rem_euclid(6.0);
        v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)
    })
}

fn srgb_to_hsl(rgb: Coords) -> Coords {
    let (hue, max, spread) = hue_of(rgb);
    let lightness = max - spread / 2.0;
    let room = lightness.min(1.0 - lightness);
    let (hue, saturation) = match hue {
        Some(hue) if room != 0.0 => (hue, (max - lightness) / room),
        hue => (hue.unwrap_or(0.0), 0.0),
    };
    // Outside sRGB the room can be negative, which puts the color across the wheel.
    let hue = match saturation < 0.0 {
        true => wheel(hue + 180.0),
        false => hue,
    };
    [hue, saturation.abs() * 100.0, lightness * 100.0]
}

fn hsl_to_srgb([hue, saturation, lightness]: Coords) -> Coords {
    let (s, l) = (saturation / 100.0, lightness / 100.0);
    [0.0, 8.0, 4.0].map(|n| {
        let k = (n + hue / 30.0).rem_euclid(12.0);
        l - s * l.min(1.0 - l) * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    })
}

/// CSS's named colors, each followed by its hex digits.
const NAMED: &str = "aliceblue:f0f8ff antiquewhite:faebd7 aqua:00ffff aquamarine:7fffd4 \
    azure:f0ffff beige:f5f5dc bisque:ffe4c4 black:000000 blanchedalmond:ffebcd blue:0000ff \
    blueviolet:8a2be2 brown:a52a2a burlywood:deb887 cadetblue:5f9ea0 chartreuse:7fff00 \
    chocolate:d2691e coral:ff7f50 cornflowerblue:6495ed cornsilk:fff8dc crimson:dc143c \
    cyan:00ffff darkblue:00008b darkcyan:008b8b darkgoldenrod:b8860b darkgray:a9a9a9 \
    darkgreen:006400 darkgrey:a9a9a9 darkkhaki:bdb76b darkmagenta:8b008b darkolivegreen:556b2f \
    darkorange:ff8c00 darkorchid:9932cc darkred:8b0000 darksalmon:e9967a darkseagreen:8fbc8f \
    darkslateblue:483d8b darkslategray:2f4f4f darkslategrey:2f4f4f darkturquoise:00ced1 \
    darkviolet:9400d3 deeppink:ff1493 deepskyblue:00bfff dimgray:696969 dimgrey:696969 \
    dodgerblue:1e90ff firebrick:b22222 floralwhite:fffaf0 forestgreen:228b22 fuchsia:ff00ff \
    gainsboro:dcdcdc ghostwhite:f8f8ff gold:ffd700 goldenrod:daa520 gray:808080 green:008000 \
    greenyellow:adff2f grey:808080 honeydew:f0fff0 hotpink:ff69b4 indianred:cd5c5c indigo:4b0082 \
    ivory:fffff0 khaki:f0e68c lavender:e6e6fa lavenderblush:fff0f5 lawngreen:7cfc00 \
    lemonchiffon:fffacd lightblue:add8e6 lightcoral:f08080 lightcyan:e0ffff \
    lightgoldenrodyellow:fafad2 lightgray:d3d3d3 lightgreen:90ee90 lightgrey:d3d3d3 \
    lightpink:ffb6c1 lightsalmon:ffa07a lightseagreen:20b2aa lightskyblue:87cefa \
    lightslategray:778899 lightslategrey:778899 lightsteelblue:b0c4de lightyellow:ffffe0 \
    lime:00ff00 limegreen:32cd32 linen:faf0e6 magenta:ff00ff maroon:800000 \
    mediumaquamarine:66cdaa mediumblue:0000cd mediumorchid:ba55d3 mediumpurple:9370db \
    mediumseagreen:3cb371 mediumslateblue:7b68ee mediumspringgreen:00fa9a mediumturquoise:48d1cc \
    mediumvioletred:c71585 midnightblue:191970 mintcream:f5fffa mistyrose:ffe4e1 moccasin:ffe4b5 \
    navajowhite:ffdead navy:000080 oldlace:fdf5e6 olive:808000 olivedrab:6b8e23 orange:ffa500 \
    orangered:ff4500 orchid:da70d6 palegoldenrod:eee8aa palegreen:98fb98 paleturquoise:afeeee \
    palevioletred:db7093 papayawhip:ffefd5 peachpuff:ffdab9 peru:cd853f pink:ffc0cb plum:dda0dd \
    powderblue:b0e0e6 purple:800080 rebeccapurple:663399 red:ff0000 rosybrown:bc8f8f \
    royalblue:4169e1 saddlebrown:8b4513 salmon:fa8072 sandybrown:f4a460 seagreen:2e8b57 \
    seashell:fff5ee sienna:a0522d silver:c0c0c0 skyblue:87ceeb slateblue:6a5acd slategray:708090 \
    slategrey:708090 snow:fffafa springgreen:00ff7f steelblue:4682b4 tan:d2b48c teal:008080 \
    thistle:d8bfd8 tomato:ff6347 turquoise:40e0d0 violet:ee82ee wheat:f5deb3 white:ffffff \
    whitesmoke:f5f5f5 yellow:ffff00 yellowgreen:9acd32";
