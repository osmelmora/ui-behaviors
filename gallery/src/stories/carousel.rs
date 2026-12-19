use std::num::NonZeroUsize;
use std::time::Duration;

use rune::{Cx, El, Tx, col, el, row, text};
use rune_ui_behaviors::testing::{
    CarouselPattern, ExpectedEdge, ExpectedOrientation, Pattern, RotatingCarouselPattern,
};
use rune_ui_behaviors::{
    Carousel, CarouselState, IndicatorView, PlayButtonView, SlideView, StepButtonView, lens,
};
use ui_behaviors::{Carousel as Model, Edge, Item, LayoutDirection, Orientation};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

const LTR: LayoutDirection = LayoutDirection::LeftToRight;

struct Photo(&'static str);

impl Item for Photo {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.0
    }
    fn label(&self) -> &str {
        self.0
    }
}

#[derive(Clone, Copy)]
struct Setup {
    photos: &'static [&'static str],
    per_page: usize,
    edge: Edge,
    orientation: Orientation,
    /// How long each page shows before the next one comes by itself, in seconds.
    interval: Option<u32>,
}

const ONE: Setup = Setup {
    photos: &["Lake", "Peak", "Shore", "Dune", "Cliff"],
    per_page: 1,
    edge: Edge::Wrap,
    orientation: Orientation::Horizontal,
    interval: None,
};

const THREE: Setup = Setup {
    photos: &["Lake", "Peak", "Shore", "Dune", "Cliff", "Cave", "Fjord"],
    per_page: 3,
    edge: Edge::Clamp,
    orientation: Orientation::Horizontal,
    interval: None,
};

const VERTICAL: Setup = Setup {
    edge: Edge::Clamp,
    orientation: Orientation::Vertical,
    ..ONE
};

const ROTATING: Setup = Setup {
    interval: Some(4),
    ..ONE
};

pub struct CarouselStory {
    setup: Setup,
    photos: Vec<Photo>,
    carousel: CarouselState<&'static str>,
    turns: usize,
    slot: Slot,
}

staged!(CarouselStory);

fn with(setup: Setup) -> CarouselStory {
    let per_page = NonZeroUsize::new(setup.per_page).expect("slides to a page");
    let model = Model::new(per_page, setup.edge);
    let model = match setup.interval {
        Some(seconds) => model.rotating(Duration::from_secs(seconds.into())),
        None => model,
    };
    CarouselStory {
        setup,
        photos: setup.photos.iter().copied().map(Photo).collect(),
        carousel: CarouselState::new(model),
        turns: 0,
        slot: Slot::default(),
    }
}

/// A tile with the photo's name, its space from the next inside its own share of the viewport.
fn slide(p: Pal) -> impl Fn(&CarouselStory, &SlideView<'_, &'static str>) -> El {
    move |s, slide| {
        let share = 1.0 / s.setup.per_page as f32;
        let tile = row()
            .w_full()
            .h_full()
            .center()
            .radius(look::RADIUS)
            .fill(p.accent_soft)
            .child(
                text(slide.label.to_string())
                    .font(look::TITLE)
                    .color(p.text),
            );
        let share = match s.setup.orientation {
            Orientation::Horizontal => col().w_frac(share).h_full(),
            Orientation::Vertical => col().h_frac(share).w_full(),
        };
        share
            .padding(4.0)
            .radius(look::RADIUS)
            .focus_ring(2.0, -2.0, p.accent)
            .child(tile)
    }
}

fn button(p: Pal) -> impl Fn(&CarouselStory, &StepButtonView) -> El {
    move |s, button| {
        let arrow = match (s.setup.orientation, button.forward) {
            (Orientation::Horizontal, true) => "›",
            (Orientation::Horizontal, false) => "‹",
            (Orientation::Vertical, true) => "↓",
            (Orientation::Vertical, false) => "↑",
        };
        look::button(p, arrow).opacity(if button.disabled { 0.4 } else { 1.0 })
    }
}

/// A dot, in a box a finger can press.
fn indicator(p: Pal) -> impl Fn(&CarouselStory, &IndicatorView) -> El {
    move |_, indicator| {
        let ink = if indicator.selected {
            p.accent
        } else {
            p.faint
        };
        row()
            .size(24.0, 24.0)
            .center()
            .radius(12.0)
            .focus_ring(2.0, 0.0, p.accent)
            .child(el().size(8.0, 8.0).radius(4.0).fill(ink))
    }
}

fn play_button(p: Pal) -> impl Fn(&CarouselStory, &PlayButtonView) -> El {
    move |_, button| look::button(p, if button.playing { "Stop" } else { "Start" })
}

fn wiring(s: &CarouselStory) -> Carousel<CarouselStory, Vec<Photo>> {
    Carousel::new("photos", lens!(CarouselStory => photos, carousel))
        .orientation(s.setup.orientation)
        .on_page(|s: &mut CarouselStory, _, _: &mut Tx| s.turns += 1)
}

fn poll(s: &mut CarouselStory, now: f64, tx: &mut Tx) -> bool {
    wiring(s).poll(s, now, tx)
}

fn view(s: &CarouselStory, cx: &mut Cx<CarouselStory>) -> El {
    let p = look::pal(cx);
    let carousel = wiring(s)
        .slide(slide(p))
        .button(button(p))
        .indicator(indicator(p))
        .play_button(play_button(p));
    let parts = carousel.view(s, cx, LTR);
    let height = if parts.play.is_some() { 160.0 } else { 200.0 };
    let viewport = parts.viewport.h(height).radius(look::RADIUS);
    let body = match s.setup.orientation {
        Orientation::Horizontal => col()
            .w(520.0)
            .gap(10.0)
            .children(parts.play.map(|play| row().child(play)))
            .child(viewport.w_full())
            .child(
                row()
                    .gap(10.0)
                    .items_center()
                    .child(parts.previous)
                    .child(parts.indicators)
                    .child(parts.next),
            ),
        Orientation::Vertical => row()
            .gap(10.0)
            .items_center()
            .child(viewport.w(360.0))
            .child(
                col()
                    .gap(6.0)
                    .items_center()
                    .child(parts.previous)
                    .child(parts.indicators)
                    .child(parts.next),
            ),
    };
    let note = match s.setup.interval {
        Some(_) => {
            "The slides turn by themselves, and say nothing. They wait while the pointer is over them, and stop when you turn one yourself, tab into them or press Stop. They don't start by themselves if you asked the system for less motion."
        }
        None => {
            "Swipe, turn a wheel along the slides, press a button or a dot, or use the arrows, Home and End. The slides rest on a page, and Tab and a screen reader meet only the slides it shows."
        }
    };
    look::page(p, "Carousel", note)
        .child(row().child(look::stop::<CarouselStory>(p, "before", "Before")))
        .child(row().child(carousel.root(s, "Photos", LTR, body)))
        .child(row().child(look::stop::<CarouselStory>(p, "after", "After")))
        .child(look::readouts().child(look::readout(p, "turns", "Page turns", s.turns)))
}

fn pattern(s: &CarouselStory) -> Pattern {
    let setup = &s.setup;
    let count = setup.photos.len();
    let pages = count.div_ceil(setup.per_page);
    let carousel = CarouselPattern {
        root_key: "photos".into(),
        name: "Photos".into(),
        description: "carousel".into(),
        slides: (setup.photos.iter().enumerate())
            .map(|(i, photo)| format!("{photo}, {} of {count}", i + 1))
            .collect(),
        slide_description: "slide".into(),
        per_page: setup.per_page,
        orientation: match setup.orientation {
            Orientation::Horizontal => ExpectedOrientation::Horizontal,
            Orientation::Vertical => ExpectedOrientation::Vertical,
        },
        direction: LTR,
        edge: match setup.edge {
            Edge::Wrap => ExpectedEdge::Wrap,
            Edge::Clamp => ExpectedEdge::Clamp,
        },
        previous_key: "photos/previous".into(),
        previous_name: "Previous page".into(),
        next_key: "photos/next".into(),
        next_name: "Next page".into(),
        indicators_key: "photos/indicators".into(),
        indicators: (1..=pages).map(|page| format!("Page {page}")).collect(),
        said: (1..=pages)
            .map(|page| format!("Page {page} of {pages}"))
            .collect(),
    };
    match setup.interval {
        Some(seconds) => Pattern::RotatingCarousel(Box::new(RotatingCarouselPattern {
            carousel,
            interval: seconds.into(),
            before_key: "before".into(),
            play_key: "photos/play".into(),
            stop_name: "Stop slide rotation".into(),
            start_name: "Start slide rotation".into(),
        })),
        None => Pattern::Carousel(Box::new(carousel)),
    }
}

const ONE_SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to Previous"),
    Step::key(Press::Right, "Right turns the page"),
    Step::key(Press::Tab, "Tab to the page's dot"),
    Step::key(Press::Right, "Right turns the page, and focus follows"),
    Step::key(Press::End, "End goes to the last page"),
    Step::key(Press::Tab, "Tab to Next"),
    Step::key(Press::Enter, "Enter goes back to the first page"),
    Step::key(Press::Tab, "Tab leaves"),
];

const THREE_SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to Previous"),
    Step::key(Press::Tab, "Tab to the page's dot"),
    Step::key(Press::Tab, "Tab to Next"),
    Step::key(Press::Enter, "Enter shows the next three"),
    Step::key(Press::Enter, "The last page shows the last three"),
    Step::key(Press::Enter, "Next is disabled, and keeps focus"),
    Step::key(Press::Home, "Home goes to the first page"),
    Step::key(Press::Tab, "Tab leaves"),
];

const VERTICAL_SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to Previous"),
    Step::key(Press::Down, "Down turns the page"),
    Step::key(Press::Down, "Down again"),
    Step::key(Press::Up, "Up turns back"),
    Step::key(Press::End, "End goes to the last page"),
    Step::key(Press::Home, "Home goes to the first page"),
];

const ROTATING_SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab into it stops the slides"),
    Step::key(Press::Space, "Space starts them again, and soon one turns").hold(5.5),
    Step::key(Press::Right, "Right turns the page and stops them"),
    Step::key(Press::Tab, "Tab to Previous"),
    Step::key(Press::Tab, "Tab to the page's dot"),
    Step::key(Press::Tab, "Tab to Next"),
    Step::key(Press::Tab, "Tab leaves"),
];

pub static DEF: Def<CarouselStory> = Def {
    path: "Layout/Carousel",
    init: || with(ONE),
    view,
    poll: Some(poll),
    size: (720.0, 520.0),
    widget: "photos",
    variants: &[
        Variant {
            name: "One to a page",
            apply: |_| {},
            start: "before",
            script: ONE_SCRIPT,
            pattern: Some(pattern),
        },
        Variant {
            name: "Three to a page",
            apply: |s| *s = with(THREE),
            start: "before",
            script: THREE_SCRIPT,
            pattern: Some(pattern),
        },
        Variant {
            name: "Vertical",
            apply: |s| *s = with(VERTICAL),
            start: "before",
            script: VERTICAL_SCRIPT,
            pattern: Some(pattern),
        },
        Variant {
            name: "Rotating",
            apply: |s| *s = with(ROTATING),
            start: "before",
            script: ROTATING_SCRIPT,
            pattern: Some(pattern),
        },
    ],
};
