mod common;

use common::*;
use std::num::NonZeroUsize;
use ui_behaviors::carousel::{Moved, Reason};
use ui_behaviors::{Carousel, Edge, Step};

const FIVE: &str = "A, B, C, D, E";
const SEVEN: &str = "A, B, C, D, E, F, G";

fn carousel(per_page: usize, edge: Edge) -> Carousel<&'static str> {
    Carousel::new(NonZeroUsize::new(per_page).unwrap(), edge)
}

/// A carousel of `slides` that rests on `page`.
fn resting(per_page: usize, edge: Edge, slides: &[Row], page: usize) -> Carousel<&'static str> {
    let mut carousel = carousel(per_page, edge);
    let _ = carousel.rested(slides, &slides[page * per_page].label, 0.0);
    assert_eq!(carousel.page(slides), Some(page));
    carousel
}

fn sent(page: usize, to: &'static str, reason: Reason) -> Option<Moved<&'static str>> {
    Some(Moved {
        page,
        scroll_to: Some(to),
        reason,
    })
}

fn scrolled(page: usize) -> Option<Moved<&'static str>> {
    Some(Moved {
        page,
        scroll_to: None,
        reason: Reason::Scroll,
    })
}

#[test]
fn slides_make_pages_and_the_last_page_is_full() {
    let cases = [
        (1, "", ""),
        (1, "A", "A"),
        (1, "A, B, C", "A B C"),
        (3, SEVEN, "ABC DEF EFG"),
        (3, "A, B, C, D, E, F", "ABC DEF"),
        (3, "A, B", "AB"),
    ];
    for (per_page, spec, pages) in cases {
        let slides = rows(spec);
        let count = carousel(per_page, Edge::Clamp).page_count(&slides);
        let shown = (0..count).map(|page| {
            let on = resting(per_page, Edge::Clamp, &slides, page);
            let labels = slides[on.shown(&slides)].iter().map(|slide| slide.label);
            labels.collect::<String>()
        });
        assert_eq!(shown.collect::<Vec<_>>().join(" "), pages, "{spec:?}");
    }
}

#[test]
fn no_slides_have_no_page_and_nowhere_to_go() {
    let none = rows("");
    let mut carousel = carousel(1, Edge::Wrap);
    assert_eq!(carousel.page(&none), None);
    assert_eq!(carousel.shown(&none), 0..0);
    for step in [Step::Previous, Step::Next, Step::First, Step::Last] {
        assert_eq!(carousel.step_target(&none, step), None, "{step:?}");
    }
    assert_eq!(carousel.go(&none, 0, Reason::App, 0.0), None);
    assert_eq!(carousel.grabbed(&none, 0.0), None);
}

#[test]
fn stepping_stops_at_the_ends_or_wraps() {
    let slides = rows("A, B, C");
    let cases = [
        (Edge::Clamp, 2, Step::Next, None),
        (Edge::Clamp, 0, Step::Previous, None),
        (Edge::Wrap, 2, Step::Next, Some(0)),
        (Edge::Wrap, 0, Step::Previous, Some(2)),
        (Edge::Clamp, 1, Step::Next, Some(2)),
        (Edge::Clamp, 1, Step::Previous, Some(0)),
        (Edge::Wrap, 1, Step::Next, Some(2)),
        (Edge::Clamp, 1, Step::First, Some(0)),
        (Edge::Clamp, 1, Step::Last, Some(2)),
        (Edge::Wrap, 0, Step::First, None),
        (Edge::Wrap, 2, Step::Last, None),
    ];
    for (edge, page, step, to) in cases {
        let carousel = resting(1, edge, &slides, page);
        let why = format!("{edge:?}, page {page}, {step:?}");
        assert_eq!(carousel.step_target(&slides, step), to, "{why}");
    }
}

#[test]
fn one_page_goes_nowhere_even_when_it_wraps() {
    for (per_page, spec) in [(1, "A"), (3, "A, B, C"), (3, "A, B")] {
        let carousel = carousel(per_page, Edge::Wrap);
        for step in [Step::Previous, Step::Next, Step::First, Step::Last] {
            let to = carousel.step_target(&rows(spec), step);
            assert_eq!(to, None, "{per_page} of {spec:?}, {step:?}");
        }
    }
}

#[test]
fn going_to_a_page_names_its_first_slide_and_why() {
    let slides = rows(SEVEN);
    let mut carousel = carousel(3, Edge::Clamp);
    for (page, to, reason) in [
        (1, "D", Reason::Next),
        (2, "G", Reason::Keys),
        (0, "A", Reason::Indicator),
        (2, "G", Reason::App),
        (1, "D", Reason::Previous),
    ] {
        assert_eq!(
            carousel.go(&slides, page, reason, 0.0),
            sent(page, to, reason)
        );
        assert_eq!(carousel.page(&slides), Some(page));
    }
}

#[test]
fn going_to_the_page_shown_or_one_that_is_not_there_does_nothing() {
    let slides = rows(FIVE);
    let mut carousel = resting(1, Edge::Wrap, &slides, 2);
    for page in [2, 5, usize::MAX] {
        assert_eq!(carousel.go(&slides, page, Reason::App, 0.0), None, "{page}");
        assert_eq!(carousel.page(&slides), Some(2));
    }
}

#[test]
fn a_carousel_sent_to_a_page_before_it_is_drawn_opens_there() {
    let slides = rows(FIVE);
    let mut carousel = carousel(1, Edge::Clamp);
    let _ = carousel.go(&slides, 3, Reason::App, 0.0);
    assert_eq!(carousel.shown(&slides), 3..4);
    assert_eq!(carousel.rested(&slides, &"D", 0.1), None, "no page change");
    assert_eq!(carousel.page(&slides), Some(3));
}

#[test]
fn resting_after_a_glide_it_asked_for_is_no_change() {
    let slides = rows(FIVE);
    let mut carousel = resting(1, Edge::Clamp, &slides, 0);
    let _ = carousel.go(&slides, 1, Reason::Next, 0.0);
    assert_eq!(carousel.rested(&slides, &"B", 0.4), None);
    assert_eq!(carousel.page(&slides), Some(1));
}

#[test]
fn a_swipe_that_rests_on_another_page_says_so_with_nothing_to_scroll() {
    let slides = rows(SEVEN);
    let mut carousel = resting(3, Edge::Clamp, &slides, 0);
    assert_eq!(carousel.grabbed(&slides, 1.0), None);
    assert_eq!(carousel.page(&slides), Some(0), "until the slides rest");
    assert_eq!(carousel.rested(&slides, &"D", 1.4), scrolled(1));
    assert_eq!(carousel.page(&slides), Some(1));
}

#[test]
fn a_swipe_back_in_mid_glide_leaves_it_on_the_page_it_rested_on() {
    let slides = rows(FIVE);
    let mut carousel = resting(1, Edge::Clamp, &slides, 1);
    let _ = carousel.go(&slides, 2, Reason::Next, 1.0);
    assert_eq!(carousel.grabbed(&slides, 1.1), scrolled(1));
    // The slides rest on B again, and the renderer says nothing: it said B last.
    assert_eq!(carousel.page(&slides), Some(1));
    assert_eq!(
        carousel.grabbed(&slides, 1.2),
        None,
        "the rest of the swipe"
    );
}

#[test]
fn a_swipe_on_in_mid_glide_rests_where_the_user_took_it() {
    let slides = rows(FIVE);
    let mut carousel = resting(1, Edge::Clamp, &slides, 0);
    let _ = carousel.go(&slides, 1, Reason::Next, 1.0);
    let _ = carousel.grabbed(&slides, 1.1);
    assert_eq!(carousel.rested(&slides, &"D", 1.6), scrolled(3));
}

#[test]
fn resting_wins_over_a_page_it_was_sent_to() {
    let slides = rows(FIVE);
    let mut carousel = resting(1, Edge::Clamp, &slides, 0);
    let _ = carousel.go(&slides, 4, Reason::App, 0.0);
    assert_eq!(carousel.rested(&slides, &"C", 0.5), scrolled(2));
}

#[test]
fn a_slide_no_row_holds_is_not_where_it_rests() {
    let slides = rows(FIVE);
    let mut carousel = resting(1, Edge::Clamp, &slides, 1);
    assert_eq!(carousel.rested(&slides, &"Z", 0.5), None);
    assert_eq!(carousel.page(&slides), Some(1));
}

#[test]
fn it_stays_with_its_slide_when_others_come_and_go() {
    let mut carousel = resting(1, Edge::Clamp, &rows(FIVE), 2);
    assert_eq!(carousel.page(&rows("X, Y, A, B, C, D")), Some(4));
    assert_eq!(carousel.page(&rows("C, D, E")), Some(0));
    let _ = carousel.go(&rows(FIVE), 3, Reason::Next, 0.0);
    assert_eq!(
        carousel.page(&rows("D, E")),
        Some(0),
        "in mid-glide as well"
    );
}

#[test]
fn when_its_slide_is_removed_the_one_that_took_its_place_goes_on() {
    let cases = [
        (1, 2, "A, B, D, E", Some(2)),
        (1, 4, "A, B, C, D", Some(3)),
        (1, 2, "", None),
        (3, 1, "A, B, C, E, F, G", Some(1)),
        (3, 2, "A, B, C", Some(0)),
    ];
    for (per_page, page, left, expected) in cases {
        let carousel = resting(per_page, Edge::Clamp, &rows(SEVEN), page);
        assert_eq!(
            carousel.page(&rows(left)),
            expected,
            "page {page} of {per_page}, with {left:?} left"
        );
    }
}

#[test]
fn a_disabled_slide_is_a_slide() {
    let slides = rows("A, !B, C");
    let mut carousel = carousel(1, Edge::Clamp);
    assert_eq!(carousel.page_count(&slides), 3);
    let _ = carousel.go(&slides, 1, Reason::Next, 0.0);
    assert_eq!(carousel.page(&slides), Some(1));
}
