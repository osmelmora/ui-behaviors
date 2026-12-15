use std::cell::Cell;
use std::f32::consts::FRAC_PI_2;

use rune::{Color, Cx, El, KeyEvent, LiveRegion, Tx, el, row, text};
use rune_ui_behaviors::testing::{AreaPattern, ExpectedAreaAxis, Pattern};
use rune_ui_behaviors::{Area, AreaState, AreaThumbView, lens};
use ui_behaviors::area::Reason;
use ui_behaviors::number::Grid;
use ui_behaviors::{Area as Model, LayoutDirection, Point};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

const SCOPE: &str = "pad";
pub(super) const SIZE: (f32, f32) = (240.0, 160.0);
const THUMB: f32 = 16.0;

struct Config {
    name: &'static str,
    surface: Surface,
    start: (f64, f64),
}

#[derive(Clone, Copy)]
enum Surface {
    Pad { x: &'static str, y: &'static str },
    Color,
}

impl Surface {
    fn labels(self) -> (&'static str, &'static str) {
        match self {
            Surface::Pad { x, y } => (x, y),
            Surface::Color => ("Saturation", "Brightness"),
        }
    }
}

const MIX: Config = Config {
    name: "Mix",
    surface: Surface::Pad {
        x: "Warmth",
        y: "Energy",
    },
    start: (30.0, 70.0),
};

const COLOR: Config = Config {
    name: "Color",
    surface: Surface::Color,
    start: (60.0, 80.0),
};

pub struct AreaStory {
    config: &'static Config,
    value: Point,
    area: AreaState,
    commits: Vec<String>,
    refuse: bool,
    app_keys: usize,
    /// The count the view last showed. A key the app's handler counts and lets through
    /// commits no new view, so the poll asks for one when the two differ.
    shown_keys: Cell<usize>,
    slot: Slot,
}

staged!(AreaStory);

fn build(config: &'static Config) -> AreaStory {
    let axis = Grid::new(0.0, 100.0, 1.0).expect("0 to 100 by 1 is a grid");
    AreaStory {
        config,
        value: Point::new(config.start.0, config.start.1),
        area: AreaState::new(Model::new(axis.clone(), axis)),
        commits: Vec::new(),
        refuse: false,
        app_keys: 0,
        shown_keys: Cell::new(0),
        slot: Slot::default(),
    }
}

fn init() -> AreaStory {
    build(&MIX)
}

fn color_words(x: f64, y: f64) -> String {
    format!("{x}% saturation, {y}% brightness")
}

pub(super) fn reason(reason: Reason) -> &'static str {
    match reason {
        Reason::TrackPress => "track-press",
        Reason::Drag => "drag",
        Reason::StepKey => "step-key",
        Reason::Imperative => "imperative",
    }
}

pub(super) fn written(p: Point) -> String {
    format!("{}, {}", p.x, p.y)
}

fn thumb(p: Pal, view: &AreaThumbView) -> El {
    let edge = if view.disabled { p.faint } else { p.accent };
    let fill = if view.dragging {
        p.accent_soft
    } else {
        p.surface
    };
    el().radius(THUMB / 2.0)
        .fill(fill)
        .outline(2.0, 0.0, edge)
        .focus_ring(2.0, 2.0, p.accent)
}

fn area(config: &'static Config) -> Area<AreaStory> {
    let area = Area::new(SCOPE, lens!(AreaStory => area), |s: &AreaStory| s.value)
        .on_change(|s: &mut AreaStory, change, _: &mut Tx| {
            if s.refuse {
                return false;
            }
            s.value = change.value;
            true
        })
        .on_commit(|s: &mut AreaStory, commit, _: &mut Tx| {
            let entry = format!("{} ({})", written(commit.value), reason(commit.reason));
            s.commits.push(entry);
        });
    match config.surface {
        Surface::Pad { x, y } => area.axis_labels(x, y),
        Surface::Color => area.value_text(|_, view| color_words(view.value.x, view.value.y)),
    }
}

fn shade(x: f32, y: f32) -> Color {
    Color {
        r: y * (1.0 - x),
        g: y * (1.0 - x / 2.0),
        b: y,
        a: 1.0,
    }
}

fn surface(p: Pal, s: &AreaStory) -> El {
    let (w, h) = SIZE;
    let pad = el().size(w, h).radius(look::RADIUS);
    if let Surface::Pad { .. } = s.config.surface {
        let [fx, fy] = [s.value.x as f32 / 100.0, s.value.y as f32 / 100.0];
        let line = |x: f32, y: f32, lw: f32, lh: f32| {
            el().absolute(x, y).size(lw, lh).fill(p.line).a11y_hidden()
        };
        return pad
            .fill(p.sunken)
            .outline(1.0, 0.0, p.line)
            .child(line(fx * w, 0.0, 1.0, h))
            .child(line(0.0, (1.0 - fy) * h, w, 1.0));
    }
    tints_and_shades(shade(1.0, 1.0))
}

/// Every saturation of `pure`, left to right, and every brightness, bottom to top.
pub(super) fn tints_and_shades(pure: Color) -> El {
    let (w, h) = SIZE;
    let layer = || {
        el().absolute(0.0, 0.0)
            .size(w, h)
            .radius(look::RADIUS)
            .a11y_hidden()
    };
    let white = [(0.0, Color::WHITE), (1.0, Color::WHITE.alpha(0.0))];
    el().size(w, h)
        .radius(look::RADIUS)
        .fill(pure)
        .child(layer().linear_gradient(FRAC_PI_2, white))
        .child(layer().gradient(Color::BLACK.alpha(0.0), Color::BLACK))
}

pub(super) fn readout(p: Pal, key: &'static str, caption: &str, value: String, width: f32) -> El {
    row()
        .gap(4.0)
        .center_y()
        .child(text(caption.to_owned()).font(look::SMALL).color(p.muted))
        .child(
            el().key(key)
                .role("status")
                .live_region(LiveRegion::Off)
                .label(value.clone())
                .w(width)
                .child(
                    text(value)
                        .font(look::SMALL_STRONG)
                        .color(p.text)
                        .w(width)
                        .truncate()
                        .a11y_hidden(),
                ),
        )
}

fn poll(s: &mut AreaStory, _: f64, _: &mut Tx) -> bool {
    s.app_keys != s.shown_keys.get()
}

fn view(s: &AreaStory, cx: &mut Cx<AreaStory>) -> El {
    s.shown_keys.set(s.app_keys);
    let p = look::pal(cx);
    let config = s.config;
    let widget = area(config).thumb(move |_, view| thumb(p, view)).view(
        s,
        cx,
        config.name,
        LayoutDirection::LeftToRight,
        surface(p, s),
    );
    let (x_label, y_label) = config.surface.labels();
    let axes = row()
        .gap(12.0)
        .child(look::caption(p, &format!("{x_label} runs left to right.")))
        .child(look::caption(p, &format!("{y_label} runs bottom to top.")))
        .a11y_hidden();
    let mut beside = row()
        .gap(16.0)
        .center_y()
        .px(THUMB / 2.0)
        .py(THUMB / 2.0)
        .child(widget);
    if let Surface::Color = config.surface {
        let [fx, fy] = [s.value.x as f32 / 100.0, s.value.y as f32 / 100.0];
        beside = beside.child(
            el().size(40.0, 40.0)
                .radius(look::RADIUS)
                .fill(shade(fx, fy))
                .outline(1.0, 0.0, p.line)
                .a11y_hidden(),
        );
    }
    let locked = s.area.model().disabled();
    let lock = look::button(p, "Lock")
        .key("lock")
        .role("button")
        .label("Lock")
        .checked(locked)
        .on_press(|s: &mut AreaStory, tx: &mut Tx| {
            let locked = s.area.model().disabled();
            area(s.config).set_disabled(s, !locked, tx);
        });
    let reset = look::button(p, "Reset")
        .key("reset")
        .role("button")
        .label("Reset")
        .on_press(|s: &mut AreaStory, tx: &mut Tx| {
            let (x, y) = s.config.start;
            area(s.config).set(s, Point::new(x, y), tx);
        });
    let refuse_words = match s.refuse {
        true => "Take changes",
        false => "Refuse changes",
    };
    let refuse = look::button(p, refuse_words)
        .key("refuse")
        .role("button")
        .label(refuse_words)
        .on_press(|s: &mut AreaStory| s.refuse = !s.refuse);
    let note = "Press or drag on the surface to pick a point. Focus the thumb and press an arrow \
                to step one axis by one, or by ten with Shift. Page Up and Page Down step the \
                vertical axis by ten, and Home and End take the horizontal axis to its ends. Lock \
                stops changes.";
    look::page(p, "Area", note)
        .child(row().child(look::stop::<AreaStory>(p, "before", "Before")))
        .child(
            row()
                .on_key(|s: &mut AreaStory, _: &KeyEvent, _: &mut Tx| {
                    s.app_keys += 1;
                    false
                })
                .child(beside),
        )
        .child(axes)
        .child(row().child(look::stop::<AreaStory>(p, "after", "After")))
        .child(row().gap(8.0).child(lock).child(reset).child(refuse))
        .child(
            look::readouts()
                .child(readout(p, "value", "Value", written(s.value), 60.0))
                .child(readout(
                    p,
                    "commits",
                    "Commits",
                    s.commits.join("; "),
                    420.0,
                ))
                .child(readout(
                    p,
                    "app-keys",
                    "Keys that reached the app",
                    s.app_keys.to_string(),
                    30.0,
                )),
        )
}

fn axis(label: &str) -> ExpectedAreaAxis {
    ExpectedAreaAxis {
        min: 0.0,
        max: 100.0,
        step: 1.0,
        label: Some(label.to_owned()),
    }
}

fn pattern(s: &AreaStory) -> Pattern {
    let config = s.config;
    let (x_label, y_label) = config.surface.labels();
    Pattern::Area(Box::new(AreaPattern {
        surface_key: SCOPE.into(),
        thumb_key: format!("{SCOPE}/thumb"),
        name: config.name.into(),
        before_key: "before".into(),
        after_key: "after".into(),
        x: axis(x_label),
        y: axis(y_label),
        initial: (s.value.x, s.value.y),
        value_text: matches!(config.surface, Surface::Color)
            .then_some(color_words as fn(f64, f64) -> String),
        rtl: false,
        value_key: "value".into(),
        commits_key: "commits".into(),
        app_keys_key: "app-keys".into(),
        refuse_key: "refuse".into(),
        disable_key: "lock".into(),
    }))
}

const MIX_KEYS: &[Step] = &[
    Step::key(Press::Tab, "Tab onto the thumb"),
    Step::key(Press::Right, "Right adds one warmth"),
    Step::key(Press::Up, "Up adds one energy"),
    Step::key(Press::Right, "Shift with Right adds ten warmth").shift(),
    Step::key(Press::PageDown, "Page Down takes ten energy off"),
    Step::key(Press::Home, "Home takes warmth to 0"),
    Step::key(Press::End, "End takes warmth to 100"),
    Step::key(Press::Right, "Alt with Right changes nothing").alt(),
    Step::key(Press::Tab, "Tab leaves"),
];

const COLOR_KEYS: &[Step] = &[
    Step::key(Press::Tab, "Tab onto the thumb"),
    Step::key(Press::Right, "Right adds 1% saturation"),
    Step::key(Press::Down, "Down takes 1% brightness off"),
    Step::key(Press::Up, "Shift with Up adds 10% brightness").shift(),
    Step::key(Press::Tab, "Tab leaves"),
];

pub static DEF: Def<AreaStory> = Def {
    path: "Direct manipulation/Area",
    init,
    view,
    poll: Some(poll),
    size: (720.0, 560.0),
    widget: SCOPE,
    variants: &[
        Variant {
            name: "XY pad",
            apply: |_| {},
            start: "before",
            script: MIX_KEYS,
            pattern: Some(pattern),
        },
        Variant {
            name: "Color",
            apply: |s| *s = build(&COLOR),
            start: "before",
            script: COLOR_KEYS,
            pattern: Some(pattern),
        },
    ],
};
