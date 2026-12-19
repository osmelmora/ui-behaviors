use std::num::NonZeroUsize;
use std::time::Duration;

use rune::{BoolHandler, Cx, El, Env, Key, KeyEvent, LiveRegion, Runtime, Tx, col, el, row, text};
use rune_ui_behaviors::testing::{
    CarouselPattern, ExpectedEdge, ExpectedOrientation, Pattern, PatternError,
    RotatingCarouselPattern, check_pattern,
};
use rune_ui_behaviors::{Carousel, CarouselState, CarouselWords, RotationWords, lens};
use ui_behaviors::carousel::Reason;
use ui_behaviors::{Carousel as Model, Edge, Item, LayoutDirection, Orientation};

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

const PHOTOS: [&str; 7] = ["Lake", "Peak", "Shore", "Dune", "Cliff", "Cave", "Fjord"];

#[derive(Clone, Copy)]
struct Config {
    photos: usize,
    per_page: usize,
    edge: Edge,
    orientation: Orientation,
    dir: LayoutDirection,
    /// How long each page shows in a carousel that turns by itself, in seconds.
    interval: Option<f64>,
}

const ONE: Config = Config {
    photos: 5,
    per_page: 1,
    edge: Edge::Clamp,
    orientation: Orientation::Horizontal,
    dir: LayoutDirection::LeftToRight,
    interval: None,
};

const ROTATING: Config = Config {
    photos: 3,
    interval: Some(3.0),
    ..ONE
};

const THREE: Config = Config {
    photos: 7,
    per_page: 3,
    ..ONE
};

/// How the app breaks the carousel it draws.
#[derive(Clone, Copy, PartialEq)]
enum Broken {
    /// The app draws an indicator less than there are pages.
    IndicatorMissing,
    /// The slide after the page shown is left for a reader to find.
    HiddenSlideRead,
    /// A slide is left for a reader to find under a name the app never gave one.
    StrangeSlideRead,
    /// The slides are described as nothing.
    SlideUndescribed,
    /// The region is described as nothing.
    RootUndescribed,
    /// Two slides fill the width of one, so two pages rest at one offset.
    SlidesTooNarrow,
    /// A page change says nothing.
    Silent,
    /// The carousel wraps where the app says it stops.
    Wraps,
    /// The app's own key handler replaces the root's, so no key turns the page.
    KeysUnheard,
    /// A page turned by a key from a button takes focus to Previous.
    KeysMoveFocus,
    /// The indicators are a group and no tab list.
    IndicatorsNoTabList,
    /// A page turned from an indicator takes focus to Previous.
    IndicatorLosesFocus,
    /// Tab on an indicator goes to another one.
    IndicatorsManyStops,
    /// Something lies over the indicators and takes their presses.
    IndicatorsCovered,
    /// The app never polls the carousel, so nothing turns by itself.
    Unpolled,
    /// Each page shows for a second more than the app says.
    Slow,
    /// Each page shows for a second less than the app says.
    Hasty,
    /// The rotation stops on the last page.
    RotationEnds,
    /// A page that turns by itself is said.
    RotationSaid,
    /// The button that stops and starts it has one name.
    PlayNameStuck,
    /// The app draws no button that stops it.
    PlayMissing,
    /// The app's own hover handler replaces the root's.
    HoverUnheard,
    /// The time left is lost under the pointer: the page gets its full time again.
    HoverRestarts,
    /// The app's own focus handler replaces the root's.
    FocusUnheard,
    /// It goes on turning after a press on Next or Previous.
    StepGoesOn,
    /// Space on the button that starts it takes focus to Previous.
    PlayLosesFocus,
    /// The button that stops it is out of the Tab order.
    PlayUntabbable,
    /// Keyboard focus that comes in on Next starts the rotation again.
    NextFocusGoesOn,
    /// Only the pointer over Next holds the page, not the pointer over the slides.
    HoverOnNextOnly,
    /// The first page shows for a second less than the app says, the others for as long.
    FirstPageShort,
}

struct App {
    config: Config,
    broken: Option<Broken>,
    /// The page has a group outside the carousel named like its first slide.
    namesake: bool,
    photos: Vec<Photo>,
    carousel: CarouselState<&'static str>,
}

fn carousel(s: &App) -> Carousel<App, Vec<Photo>> {
    let words = CarouselWords::default();
    let words = match s.broken {
        Some(Broken::SlideUndescribed) => CarouselWords {
            slide: |_| String::new(),
            ..words
        },
        Some(Broken::RootUndescribed) => CarouselWords {
            carousel: |_| String::new(),
            ..words
        },
        Some(Broken::Silent) => CarouselWords {
            moved: |_, _, _| String::new(),
            ..words
        },
        _ => words,
    };
    let rotation_words = match s.broken {
        Some(Broken::PlayNameStuck) => RotationWords {
            start: RotationWords::default().stop,
            ..RotationWords::default()
        },
        _ => RotationWords::default(),
    };
    Carousel::new("photos", lens!(App => photos, carousel))
        .words(words)
        .rotation_words(rotation_words)
        .orientation(s.config.orientation)
        .slide(|s: &App, slide| {
            let narrow = match s.broken {
                Some(Broken::SlidesTooNarrow) => 2.0,
                _ => 1.0,
            };
            let share = 1.0 / (s.config.per_page as f32 * narrow);
            let drawn = text(slide.label.to_string());
            match s.config.orientation {
                Orientation::Horizontal => el().w_frac(share).h_full().child(drawn),
                Orientation::Vertical => el().h_frac(share).w_full().child(drawn),
            }
        })
        .indicator(|s: &App, indicator| {
            let pages = s.photos.len().div_ceil(s.config.per_page);
            let left_out =
                s.broken == Some(Broken::IndicatorMissing) && indicator.page + 1 == pages;
            match left_out {
                true => el().a11y_hidden(),
                false => el().size(12.0, 12.0),
            }
        })
        .on_page(|s: &mut App, moved, tx: &mut Tx| {
            let last = moved.page + 1 == s.photos.len();
            match (s.broken, moved.reason) {
                (Some(Broken::RotationSaid), Reason::Rotation) => {
                    tx.announce(format!("Page {}", moved.page + 1), LiveRegion::Polite);
                }
                (Some(Broken::RotationEnds), Reason::Rotation) if last => {
                    carousel(s).set_playing(s, false, tx);
                }
                (Some(Broken::StepGoesOn), Reason::Next | Reason::Previous) => {
                    carousel(s).set_playing(s, true, tx);
                }
                _ => {}
            }
            let taken_after = match s.broken {
                Some(Broken::KeysMoveFocus) => Reason::Keys,
                Some(Broken::IndicatorLosesFocus) => Reason::Indicator,
                _ => return,
            };
            if moved.reason == taken_after {
                // After the carousel's own focus move.
                tx.read_layout("photos/previous", |_: &mut App, _, tx: &mut Tx| {
                    tx.focus("photos/previous", true);
                });
            }
        })
}

fn starts(s: &mut App, tx: &mut Tx) {
    carousel(s).set_playing(s, true, tx);
}

fn starts_over(s: &mut App, tx: &mut Tx) {
    for playing in [false, true] {
        carousel(s).set_playing(s, playing, tx);
    }
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let dir = s.config.dir;
    let carousel = carousel(s);
    let parts = carousel.view(s, cx, dir);
    let leaked = (s.broken == Some(Broken::HiddenSlideRead)).then(|| {
        let after = s.carousel.model().shown(&s.photos).end;
        let count = s.photos.len();
        let name = match s.photos.get(after) {
            Some(photo) => format!("{}, {} of {count}", photo.0, after + 1),
            None => "none".to_owned(),
        };
        el().role("group").role_description("slide").label(name)
    });
    let strange = (s.broken == Some(Broken::StrangeSlideRead))
        .then(|| el().role("group").role_description("slide").label("Stale"));
    let indicators = match s.broken {
        Some(Broken::IndicatorsNoTabList) => parts.indicators.role("group"),
        Some(Broken::IndicatorsManyStops) => {
            parts
                .indicators
                .on_key_preview(|_: &mut App, ev: &KeyEvent, tx: &mut Tx| {
                    let tab = ev.key == Key::Tab;
                    if tab {
                        tx.focus("photos/page/0", true);
                    }
                    tab
                })
        }
        _ => parts.indicators,
    };
    let cover = (s.broken == Some(Broken::IndicatorsCovered)).then(|| {
        el().absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .on_press(|_: &mut App, _: &mut Tx| {})
    });
    let play = match s.broken {
        Some(Broken::PlayMissing) => None,
        Some(Broken::PlayLosesFocus) => parts.play.map(|play| {
            play.on_key_preview(|_: &mut App, ev: &KeyEvent, tx: &mut Tx| {
                if ev.key == Key::Text(" ".into()) {
                    // After the press, which still lands on the button.
                    tx.read_layout("photos/play", |_: &mut App, _, tx: &mut Tx| {
                        tx.focus("photos/previous", true);
                    });
                }
                false
            })
        }),
        Some(Broken::PlayUntabbable) => parts.play.map(|play| play.tab_index(-1)),
        _ => parts.play,
    };
    // A second root around Next holds the page under the pointer there, as the first no longer
    // does.
    let next = match s.broken {
        Some(Broken::HoverOnNextOnly) => Carousel::new("hover", lens!(App => photos, carousel))
            .root(s, "Next", dir, row().child(parts.next))
            .on_key(|_: &mut App, _, _| false)
            .on_focus_within_change(|_: &mut App, _, _| {}),
        _ => parts.next,
    };
    let body = col()
        .w_full()
        .children(play)
        .child(parts.viewport.w_full().h(120.0))
        .child(row().child(parts.previous).child(next))
        .child(row().child(indicators).children(cover))
        .children(leaked)
        .children(strange);
    let root = carousel.root(s, "Photos", dir, body);
    let root = match s.broken {
        Some(Broken::KeysUnheard) => root.on_key(|_: &mut App, _, _| false),
        Some(Broken::HoverUnheard) => root.on_hover_change(|_: &mut App, _, _| {}),
        Some(Broken::HoverRestarts) => {
            root.chain_on_hover_change_handler(BoolHandler::new(|s: &mut App, over: bool, tx| {
                if !over {
                    starts_over(s, tx);
                }
            }))
        }
        Some(Broken::FocusUnheard) => root.on_focus_within_change(|_: &mut App, _, _| {}),
        Some(Broken::NextFocusGoesOn) => {
            let was_playing = s.carousel.model().playing();
            root.chain_on_focus_within_change(move |s: &mut App, within, tx: &mut Tx| {
                if was_playing && within && tx.focus_within("photos/next") {
                    starts(s, tx);
                }
            })
        }
        Some(Broken::HoverOnNextOnly) => root.on_hover_change(|_: &mut App, _, _| {}),
        _ => root,
    };
    let namesake = s.namesake.then(|| {
        let name = format!("{}, 1 of {}", PHOTOS[0], s.photos.len());
        el().role("group").label(name).size(40.0, 20.0)
    });
    let before = el()
        .key("before")
        .role("button")
        .label("Before")
        .focusable(true)
        .size(40.0, 10.0);
    col()
        .size(300.0, 300.0)
        .children(namesake)
        .child(before)
        .child(root)
}

fn poll(s: &mut App, now: f64, tx: &mut Tx) -> bool {
    // The app sets the interval it says in place, after the first page's time began.
    let says = s.config.interval.map(Duration::from_secs_f64);
    if s.broken == Some(Broken::FirstPageShort)
        && now > 0.5
        && s.carousel.model().interval() != says
    {
        let model = s.carousel.model().clone().rotating(says.unwrap());
        s.carousel = CarouselState::new(model);
    }
    carousel(s).poll(s, now, tx)
}

fn run(config: Config, broken: Option<Broken>) -> Runtime<App> {
    let edge = match broken {
        Some(Broken::Wraps) => Edge::Wrap,
        _ => config.edge,
    };
    let per_page = NonZeroUsize::new(config.per_page).unwrap();
    let model = Model::new(per_page, edge);
    let model = match config.interval {
        Some(seconds) => {
            let seconds = match broken {
                Some(Broken::Slow) => seconds + 1.0,
                Some(Broken::Hasty | Broken::FirstPageShort) => seconds - 1.0,
                _ => seconds,
            };
            model.rotating(Duration::from_secs_f64(seconds))
        }
        None => model,
    };
    let app = App {
        config,
        broken,
        namesake: false,
        photos: PHOTOS[..config.photos].iter().copied().map(Photo).collect(),
        carousel: CarouselState::new(model),
    };
    let mut rt = Runtime::new(app, view, (300.0, 300.0), Env::default());
    if broken != Some(Broken::Unpolled) {
        rt.poll = Some(poll);
    }
    rt.frame(0.0);
    rt
}

fn pattern(c: &Config) -> CarouselPattern {
    let pages = c.photos.div_ceil(c.per_page);
    let slide = |(i, name): (usize, &&str)| format!("{name}, {} of {}", i + 1, c.photos);
    CarouselPattern {
        root_key: "photos".into(),
        name: "Photos".into(),
        description: "carousel".into(),
        slides: PHOTOS[..c.photos].iter().enumerate().map(slide).collect(),
        slide_description: "slide".into(),
        per_page: c.per_page,
        orientation: match c.orientation {
            Orientation::Horizontal => ExpectedOrientation::Horizontal,
            Orientation::Vertical => ExpectedOrientation::Vertical,
        },
        direction: c.dir,
        edge: match c.edge {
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
    }
}

/// The pattern the app says `c` keeps, rotating or not.
fn expected(c: &Config) -> Pattern {
    let carousel = pattern(c);
    match c.interval {
        Some(interval) => Pattern::RotatingCarousel(Box::new(RotatingCarouselPattern {
            carousel,
            interval,
            before_key: "before".into(),
            play_key: "photos/play".into(),
            stop_name: "Stop slide rotation".into(),
            start_name: "Start slide rotation".into(),
        })),
        None => Pattern::Carousel(Box::new(carousel)),
    }
}

fn passes(c: Config) {
    let mut rt = run(c, None);
    match check_pattern(&mut rt, expected(&c)) {
        Ok(report) => assert!(report.assertions > 100, "{}", report.assertions),
        Err(error) => panic!("{error:?}"),
    }
}

/// What the checker says is wrong, at which step.
fn fails(c: Config, broken: Broken) -> String {
    let mut rt = run(c, Some(broken));
    match check_pattern(&mut rt, expected(&c)) {
        Err(PatternError::Assertion { step, .. }) => step,
        other => panic!("the checker missed it: {other:?}"),
    }
}

#[test]
fn one_slide_to_a_page_that_stops_at_the_ends() {
    passes(ONE);
}

#[test]
fn one_slide_to_a_page_that_wraps() {
    passes(Config {
        edge: Edge::Wrap,
        ..ONE
    });
}

#[test]
fn seven_slides_three_to_a_page() {
    passes(THREE);
}

#[test]
fn seven_slides_three_to_a_page_right_to_left() {
    passes(Config {
        dir: LayoutDirection::RightToLeft,
        ..THREE
    });
}

#[test]
fn a_vertical_carousel() {
    passes(Config {
        orientation: Orientation::Vertical,
        ..ONE
    });
}

#[test]
fn a_missing_indicator_fails() {
    assert_eq!(
        fails(THREE, Broken::IndicatorMissing),
        "start: one indicator per page, and which is selected"
    );
}

#[test]
fn a_hidden_slide_left_in_the_tree_fails() {
    for config in [ONE, THREE] {
        assert_eq!(
            fails(config, Broken::HiddenSlideRead),
            "start: the slides a reader finds, and what each is"
        );
    }
}

#[test]
fn a_readable_slide_whose_name_nobody_expects_fails() {
    assert_eq!(
        fails(ONE, Broken::StrangeSlideRead),
        "start: the slides a reader finds, and what each is"
    );
}

#[test]
fn a_group_outside_the_carousel_named_like_a_slide_is_none_of_its_slides() {
    let mut rt = run(ONE, None);
    rt.update(|s, _| s.namesake = true);
    let result = check_pattern(&mut rt, Pattern::Carousel(Box::new(pattern(&ONE))));
    assert!(result.is_ok(), "{result:?}");
}

#[test]
fn a_slide_or_a_region_with_no_description_fails() {
    assert_eq!(
        fails(ONE, Broken::SlideUndescribed),
        "start: the slides a reader finds, and what each is"
    );
    assert_eq!(
        fails(ONE, Broken::RootUndescribed),
        "start: the region's role, name and description"
    );
}

#[test]
fn slides_too_narrow_for_their_page_fail_where_two_pages_rest_at_one_offset() {
    let step = fails(THREE, Broken::SlidesTooNarrow);
    assert!(
        step.contains("the page rests where the first did"),
        "{step}"
    );
}

#[test]
fn a_page_change_that_says_nothing_fails() {
    assert_eq!(
        fails(ONE, Broken::Silent),
        "Next on page 1: what a reader hears"
    );
}

#[test]
fn a_carousel_that_wraps_where_it_should_stop_fails_at_once() {
    assert_eq!(
        fails(ONE, Broken::Wraps),
        "start: photos/previous's role, name, whether disabled and whether it takes focus"
    );
}

#[test]
fn a_root_that_hears_no_keys_fails() {
    let step = fails(ONE, Broken::KeysUnheard);
    assert!(step.starts_with("the arrow on: "), "{step}");
}

#[test]
fn a_key_that_takes_focus_from_the_button_it_was_pressed_on_fails() {
    assert_eq!(
        fails(ONE, Broken::KeysMoveFocus),
        "the arrow on: focus and its ring"
    );
}

#[test]
fn indicators_that_are_no_tab_list_fail() {
    assert_eq!(
        fails(ONE, Broken::IndicatorsNoTabList),
        "start: the indicators' role and orientation, and whether they have a name"
    );
    assert_eq!(
        fails(ONE, Broken::IndicatorLosesFocus),
        "the arrow on from an indicator: focus and its ring"
    );
    assert_eq!(
        fails(ONE, Broken::IndicatorsManyStops),
        "Tab off the indicators: the indicators are one Tab stop"
    );
}

#[test]
fn an_indicator_no_press_reaches_fails() {
    assert_eq!(
        fails(ONE, Broken::IndicatorsCovered),
        "a press on the first indicator: the slides a reader finds, and what each is"
    );
}

#[test]
fn a_fixture_that_says_the_wrong_count_of_slides_to_a_page_fails() {
    let mut rt = run(THREE, None);
    let mut p = pattern(&THREE);
    p.per_page = 2;
    p.said.push("Page 4 of 4".into());
    match check_pattern(&mut rt, Pattern::Carousel(Box::new(p))) {
        Err(PatternError::Assertion { step, .. }) => {
            assert_eq!(step, "start: the slides a reader finds, and what each is");
        }
        other => panic!("the checker missed it: {other:?}"),
    }
}

#[test]
fn a_carousel_that_turns_by_itself() {
    passes(ROTATING);
    passes(Config {
        edge: Edge::Wrap,
        interval: Some(4.5),
        ..ROTATING
    });
}

#[test]
fn seven_slides_three_to_a_page_that_turn_by_themselves() {
    passes(Config {
        interval: Some(3.0),
        ..THREE
    });
}

#[test]
fn a_rotation_that_comes_at_another_time_or_never_fails() {
    let turn = "the page turns by itself when its time is up";
    for (broken, step) in [
        (Broken::FirstPageShort, "page 1"),
        (Broken::Unpolled, "page 1"),
        (Broken::Slow, "page 1"),
        (Broken::Hasty, "page 1"),
    ] {
        assert_eq!(fails(ROTATING, broken), format!("{step}: {turn}"));
    }
    assert_eq!(
        fails(ROTATING, Broken::RotationEnds),
        "page 2: photos/play's role and name, and whether it takes focus"
    );
}

#[test]
fn a_page_that_turns_by_itself_and_is_said_fails() {
    assert_eq!(
        fails(ROTATING, Broken::RotationSaid),
        "page 1: what a reader hears"
    );
}

#[test]
fn a_button_that_is_missing_or_never_changes_its_name_fails() {
    assert_eq!(
        fails(ROTATING, Broken::PlayMissing),
        "start: one node keyed photos/play"
    );
    assert_eq!(
        fails(ROTATING, Broken::PlayNameStuck),
        "Tab into the carousel: photos/play's role and name, and whether it takes focus"
    );
}

#[test]
fn a_rotation_the_reader_cannot_hold_or_stop_fails() {
    assert_eq!(
        fails(ROTATING, Broken::HoverUnheard),
        "the pointer over the carousel: whether the page turns by itself"
    );
    assert_eq!(
        fails(ROTATING, Broken::HoverRestarts),
        "the pointer gone again: the page turns by itself when its time is up"
    );
    assert_eq!(
        fails(ROTATING, Broken::FocusUnheard),
        "Tab into the carousel: whether the page turns by itself"
    );
    assert_eq!(
        fails(ROTATING, Broken::NextFocusGoesOn),
        "keyboard focus on Next: whether the page turns by itself"
    );
    assert_eq!(
        fails(ROTATING, Broken::HoverOnNextOnly),
        "the pointer over a slide: whether the page turns by itself"
    );
    assert_eq!(
        fails(ROTATING, Broken::StepGoesOn),
        "Next while it turns by itself: photos/play's role and name, and whether it takes focus"
    );
}

#[test]
fn a_button_tab_skips_fails() {
    assert_eq!(
        fails(ROTATING, Broken::PlayUntabbable),
        "Tab into the carousel: focus and its ring"
    );
}

#[test]
fn a_button_that_gives_its_focus_away_fails() {
    assert_eq!(
        fails(ROTATING, Broken::PlayLosesFocus),
        "Space on photos/play: focus and its ring"
    );
}

#[test]
fn a_fixture_whose_interval_is_too_short_to_read_or_not_finite_fails() {
    let Pattern::RotatingCarousel(mut p) = expected(&ROTATING) else {
        unreachable!("it rotates");
    };
    for interval in [2.0, f64::INFINITY, f64::NAN] {
        let mut rt = run(ROTATING, None);
        p.interval = interval;
        let start = rt.clock();
        match check_pattern(&mut rt, Pattern::RotatingCarousel(p.clone())) {
            Err(PatternError::Assertion { step, .. }) => {
                assert_eq!(step, "fixture: a finite interval of 3 seconds or more");
            }
            other => panic!("the checker missed {interval}: {other:?}"),
        }
        assert_eq!(rt.clock(), start, "it drove nothing for {interval}");
    }
}
