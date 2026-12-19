//! Inputs/Slider: a track and one or more thumbs, each a Tab stop with real focus.

use std::num::NonZeroU32;

use rune::{Cx, Direction, El, Tx, el, row};
use rune_ui_behaviors::testing::{ExpectedOrientation, ExpectedThumb, Pattern, SliderPattern};
use rune_ui_behaviors::{Slider, SliderState, ThumbAlignment, ThumbSize, ThumbView, lens};
use ui_behaviors::slider::{Grid, Steps};
use ui_behaviors::{LayoutDirection, Orientation, Slider as Model};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

/// Along the track, in points.
const TRACK: f32 = 300.0;
/// Across it: what a press can hit.
const THICK: f32 = 24.0;
const THUMB: f32 = 18.0;

/// One slider's data: its grid, its thumbs' names and first values, and its words for a value.
#[derive(Clone, Copy)]
pub struct Config {
    name: &'static str,
    min: f64,
    max: f64,
    step: f64,
    thumbs: &'static [(&'static str, f64)],
    large: u32,
    gap: u32,
    vertical: bool,
    rtl: bool,
    /// The thumbs stay inside the track.
    inside: bool,
    words: fn(f64) -> String,
}

fn percent(v: f64) -> String {
    format!("{v:.0} percent")
}

const VOLUME: Config = Config {
    name: "Volume",
    min: 0.0,
    max: 100.0,
    step: 1.0,
    thumbs: &[("Volume", 35.0)],
    large: 10,
    gap: 0,
    vertical: false,
    rtl: false,
    inside: false,
    words: percent,
};

fn dollars(v: f64) -> String {
    format!("${v:.0}")
}

const PRICE: Config = Config {
    name: "Price",
    min: 0.0,
    max: 500.0,
    step: 5.0,
    thumbs: &[("Minimum price", 100.0), ("Maximum price", 300.0)],
    large: 10,
    gap: 2,
    vertical: false,
    rtl: false,
    inside: false,
    words: dollars,
};

pub struct SliderStory {
    config: Config,
    slider: SliderState,
    changes: usize,
    commits: usize,
    slot: Slot,
}

staged!(SliderStory);

fn model(c: &Config) -> SliderState {
    let grid = Grid::new(c.min, c.max, c.step).expect("a grid");
    let mut model = Model::new(grid, c.thumbs.iter().map(|t| t.1))
        .expect("values on the grid")
        .with_min_gap(Steps::new(c.gap))
        .expect("a gap that fits")
        .with_large_step(NonZeroU32::new(c.large).expect("a large step"));
    if c.vertical {
        model = model.with_orientation(Orientation::Vertical);
    }
    SliderState::new(model)
}

fn with(config: Config) -> SliderStory {
    SliderStory {
        slider: model(&config),
        config,
        changes: 0,
        commits: 0,
        slot: Slot::default(),
    }
}

fn dir(c: &Config) -> LayoutDirection {
    if c.rtl {
        LayoutDirection::RightToLeft
    } else {
        LayoutDirection::LeftToRight
    }
}

fn slider(p: Pal, inside: bool) -> Slider<SliderStory> {
    let alignment = match inside {
        true => ThumbAlignment::Edge,
        false => ThumbAlignment::Center,
    };
    Slider::new("level", lens!(SliderStory => slider))
        .thumb_size(ThumbSize::new(THUMB, THUMB).expect("a thumb size"))
        .thumb_alignment(alignment)
        .thumb(move |_, t: &ThumbView| {
            el().radius(THUMB / 2.0)
                .fill(if t.active { p.accent } else { p.surface })
                .outline(2.0, 0.0, if t.disabled { p.faint } else { p.accent })
                .press(p.press)
                .focus_ring(2.0, 2.0, p.accent)
        })
        .thumb_label(|s, t| s.config.thumbs[t.index].0.to_owned())
        .value_text(|s, t| (s.config.words)(t.value))
        .on_change(|s: &mut SliderStory, _, _: &mut Tx| s.changes += 1)
        .on_commit(|s: &mut SliderStory, _, _: &mut Tx| s.commits += 1)
}

/// The track's look: a line, and the accent between the lowest thumb's centre (or the start)
/// and the highest's.
fn track(p: Pal, s: &SliderStory) -> El {
    let thumbs = s.slider.model().thumbs();
    let centre = |fraction: f64| match s.config.inside {
        true => THUMB / 2.0 + fraction as f32 * (TRACK - THUMB),
        false => fraction as f32 * TRACK,
    };
    let start = match thumbs.len() > 1 {
        true => thumbs.first().map_or(0.0, |t| centre(t.fraction)),
        false => 0.0,
    };
    let end = thumbs.last().map_or(0.0, |t| centre(t.fraction));
    let len = end - start;
    let mid = THICK / 2.0 - 2.0;
    if s.config.vertical {
        el().w(THICK)
            .h(TRACK)
            .child(
                el().absolute(mid, 0.0)
                    .w(4.0)
                    .h(TRACK)
                    .radius(2.0)
                    .fill(p.sunken),
            )
            .child(
                el().absolute(mid, TRACK - start - len)
                    .w(4.0)
                    .h(len)
                    .radius(2.0)
                    .fill(p.accent),
            )
    } else {
        // Rune mirrors an absolute place in a right to left layout itself.
        let x = start;
        el().w(TRACK)
            .h(THICK)
            .child(
                el().absolute(0.0, mid)
                    .w(TRACK)
                    .h(4.0)
                    .radius(2.0)
                    .fill(p.sunken),
            )
            .child(
                el().absolute(x, mid)
                    .w(len)
                    .h(4.0)
                    .radius(2.0)
                    .fill(p.accent),
            )
    }
}

fn view(s: &SliderStory, cx: &mut Cx<SliderStory>) -> El {
    let p = look::pal(cx);
    let c = &s.config;
    let values: Vec<String> = s.slider.model().values().into_iter().map(c.words).collect();
    let widget = slider(p, c.inside).view(s, cx, c.name, dir(c), track(p, s));
    let page = look::page(p, "Slider", "Arrows step by one, Shift with an arrow and the Page keys by ten, Home and End go to the ends. A press on the track drags the nearest thumb.")
        .child(row().child(look::stop::<SliderStory>(p, "before", "Before")))
        .child(row().gap(16.0).center_y().px(THUMB / 2.0).py(8.0).child(look::label(p, c.name)).child(widget).child(look::caption(p, &values.join(" to ")).w(160.0).dir(Direction::Ltr)))
        .child(row().child(look::stop::<SliderStory>(p, "after", "After")))
        .child(look::readouts().child(look::readout(p, "changes", "Changes", s.changes)).child(look::readout(p, "commits", "Commits", s.commits)));
    if c.rtl {
        page.dir(Direction::Rtl)
    } else {
        page.dir(Direction::Ltr)
    }
}

fn pattern(s: &SliderStory) -> Pattern {
    let c = &s.config;
    Pattern::Slider(Box::new(SliderPattern {
        group_key: "level".into(),
        name: c.name.into(),
        before_key: "before".into(),
        after_key: "after".into(),
        thumbs: c
            .thumbs
            .iter()
            .enumerate()
            .map(|(i, &(name, initial))| ExpectedThumb {
                key: format!("level/thumb/{i}"),
                name: name.into(),
                initial,
                value_text: c.words,
            })
            .collect(),
        min: c.min,
        max: c.max,
        step: c.step,
        large_steps: c.large,
        gap_steps: c.gap,
        orientation: if c.vertical {
            ExpectedOrientation::Vertical
        } else {
            ExpectedOrientation::Horizontal
        },
        rtl: c.rtl,
        thumbs_inside: c.inside,
        disabled: false,
        changes_key: "changes".into(),
        commits_key: "commits".into(),
    }))
}

const SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to the thumb"),
    Step::key(Press::Right, "Right steps up by one"),
    Step::key(Press::Right, "Shift Right takes the large step").shift(),
    Step::key(Press::PageUp, "Page Up takes it too"),
    Step::key(Press::End, "End goes to the top"),
    Step::key(Press::Home, "Home goes to the bottom"),
    Step::key(Press::Left, "Left at the bottom stays"),
    Step::key(Press::Tab, "Tab leaves"),
];

const RANGE: &[Step] = &[
    Step::key(Press::Tab, "Tab to the minimum"),
    Step::key(Press::Right, "Right steps up by five dollars"),
    Step::key(Press::PageUp, "Page Up takes ten steps"),
    Step::key(Press::Tab, "Tab to the maximum"),
    Step::key(Press::Home, "Home stops two steps above the minimum"),
    Step::key(Press::Tab, "Shift Tab back to the minimum").shift(),
    Step::key(Press::Home, "Home sends the minimum to the bottom"),
];

const RIGHT_TO_LEFT: &[Step] = &[
    Step::key(Press::Tab, "Tab to the thumb"),
    Step::key(Press::Left, "Left steps up, right to left"),
    Step::key(Press::Left, "Left again"),
    Step::key(Press::Right, "Right steps down"),
    Step::key(Press::Up, "Up steps up in either direction"),
    Step::key(Press::Tab, "Tab leaves"),
];

pub static DEF: Def<SliderStory> = Def {
    path: "Inputs/Slider",
    init: || with(VOLUME),
    view,
    poll: None,
    size: (720.0, 480.0),
    widget: "level",
    variants: &[
        Variant {
            name: "Volume",
            apply: |_| {},
            start: "before",
            script: SCRIPT,
            pattern: Some(pattern),
        },
        Variant {
            name: "Price range",
            apply: |s| *s = with(PRICE),
            start: "before",
            script: RANGE,
            pattern: Some(pattern),
        },
        Variant {
            name: "Right to left",
            apply: |s| {
                *s = with(Config {
                    rtl: true,
                    ..VOLUME
                })
            },
            start: "before",
            script: RIGHT_TO_LEFT,
            pattern: Some(pattern),
        },
        Variant {
            name: "Inside the track",
            apply: |s| {
                *s = with(Config {
                    inside: true,
                    ..PRICE
                })
            },
            start: "before",
            script: RANGE,
            pattern: Some(pattern),
        },
    ],
};
