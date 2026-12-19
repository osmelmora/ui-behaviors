mod common;

use common::*;
use std::num::NonZeroUsize;
use std::time::Duration;
use ui_behaviors::carousel::{Moved, Pause, Reason};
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

/// A carousel with one slide to a page that shows each for 5 seconds and came on screen at 0.
fn rotating(edge: Edge) -> Carousel<&'static str> {
    let mut carousel = carousel(1, edge).rotating(Duration::from_secs(5));
    assert_eq!(carousel.next_wake(), None, "it isn't on screen yet");
    carousel.resume(Pause::Offscreen, 0.0);
    carousel
}

#[test]
fn it_turns_once_per_interval_and_from_the_last_page_to_the_first() {
    let slides = rows("A, B, C");
    for edge in [Edge::Clamp, Edge::Wrap] {
        let mut carousel = rotating(edge);
        assert_eq!(carousel.interval(), Some(Duration::from_secs(5)));
        for (due, page, to) in [(5.0, 1, "B"), (10.0, 2, "C"), (15.0, 0, "A")] {
            assert_eq!(carousel.next_wake(), Some(due));
            assert_eq!(carousel.tick(&slides, due - 0.1), None, "before {due}");
            let turned = carousel.tick(&slides, due);
            assert_eq!(turned, sent(page, to, Reason::Rotation), "at {due}");
            assert!(carousel.playing());
        }
    }
}

#[test]
fn a_late_tick_turns_one_page_and_gives_it_its_full_time() {
    let slides = rows("A, B, C");
    let mut carousel = rotating(Edge::Clamp);
    let turned = carousel.tick(&slides, 17.0);
    assert_eq!(turned, sent(1, "B", Reason::Rotation));
    assert_eq!(carousel.next_wake(), Some(22.0));
}

#[test]
fn a_pause_keeps_the_time_left_and_the_last_reason_to_clear_ends_it() {
    let slides = rows("A, B, C");
    let mut carousel = rotating(Edge::Clamp);
    carousel.pause(Pause::Hover, 2.0);
    carousel.pause(Pause::Hover, 3.0);
    carousel.pause(Pause::Hidden, 4.0);
    carousel.resume(Pause::Hover, 30.0);
    assert_eq!(carousel.next_wake(), None, "the window is still hidden");
    assert_eq!(carousel.tick(&slides, 30.0), None);
    assert!(carousel.playing(), "it only waits");
    carousel.resume(Pause::Hidden, 40.0);
    assert_eq!(carousel.next_wake(), Some(43.0));
    carousel.resume(Pause::Offscreen, 41.0);
    assert_eq!(carousel.next_wake(), Some(43.0), "nothing held it");
}

#[test]
fn a_page_whose_time_was_up_when_the_pause_came_turns_as_it_ends() {
    let slides = rows("A, B, C");
    let mut carousel = rotating(Edge::Clamp);
    carousel.pause(Pause::Hover, 6.0);
    carousel.resume(Pause::Hover, 20.0);
    let turned = carousel.tick(&slides, 20.0);
    assert_eq!(turned, sent(1, "B", Reason::Rotation));
}

#[test]
fn the_user_changing_the_page_stops_it_and_the_app_gives_the_page_its_full_time() {
    let slides = rows("A, B, C");
    let by_user = [
        Reason::Previous,
        Reason::Next,
        Reason::Indicator,
        Reason::Keys,
        Reason::Scroll,
    ];
    for reason in by_user {
        for page in [0, 1] {
            let mut carousel = rotating(Edge::Clamp);
            let _ = carousel.go(&slides, page, reason, 2.0);
            assert!(!carousel.playing(), "{reason:?} to {page}");
            assert_eq!(carousel.next_wake(), None, "{reason:?} to {page}");
        }
    }
    let mut carousel = rotating(Edge::Clamp);
    let _ = carousel.go(&slides, 2, Reason::App, 2.0);
    assert_eq!(carousel.next_wake(), Some(7.0));
    let _ = carousel.go(&slides, 2, Reason::App, 3.0);
    assert_eq!(carousel.next_wake(), Some(7.0), "it was there already");
    let _ = carousel.go(&slides, 9, Reason::Next, 3.0);
    assert!(carousel.playing(), "there is no page 9");
}

#[test]
fn a_scroll_stops_it_when_the_page_changes_and_gives_the_page_its_full_time_when_not() {
    let slides = rows("A, B, C");
    let mut carousel = rotating(Edge::Clamp);
    assert_eq!(carousel.grabbed(&slides, 4.0), None);
    assert_eq!(carousel.next_wake(), Some(9.0));
    assert_eq!(carousel.rested(&slides, &"A", 4.5), None);
    assert_eq!(carousel.next_wake(), Some(9.0));
    assert_eq!(carousel.rested(&slides, &"B", 5.0), scrolled(1));
    assert!(!carousel.playing());
}

#[test]
fn the_glide_it_asked_for_ends_and_it_goes_on_and_one_the_user_takes_over_stops_it() {
    let slides = rows("A, B, C");
    let mut carousel = rotating(Edge::Clamp);
    let _ = carousel.tick(&slides, 5.0);
    assert_eq!(carousel.rested(&slides, &"B", 5.5), None);
    assert_eq!(carousel.next_wake(), Some(10.0));
    let _ = carousel.tick(&slides, 10.0);
    assert_eq!(carousel.grabbed(&slides, 10.1), scrolled(1));
    assert!(!carousel.playing());
}

#[test]
fn stopping_it_and_starting_it_again_gives_the_page_its_full_time() {
    let mut carousel = rotating(Edge::Clamp);
    carousel.set_playing(true, 2.0);
    assert_eq!(carousel.next_wake(), Some(5.0), "it played already");
    carousel.set_playing(false, 2.0);
    assert!(!carousel.playing());
    carousel.pause(Pause::Hover, 3.0);
    carousel.set_playing(true, 4.0);
    assert!(carousel.playing());
    assert_eq!(carousel.next_wake(), None, "the pointer came over it");
    carousel.resume(Pause::Hover, 8.0);
    assert_eq!(carousel.next_wake(), Some(13.0));
}

#[test]
fn with_no_other_page_it_waits_for_one() {
    for spec in ["", "A"] {
        let mut carousel = rotating(Edge::Clamp);
        assert_eq!(carousel.tick(&rows(spec), 5.0), None, "{spec:?}");
        assert_eq!(carousel.next_wake(), Some(10.0), "{spec:?}");
        let turned = carousel.tick(&rows("A, B"), 10.0);
        assert_eq!(turned, sent(1, "B", Reason::Rotation), "{spec:?}");
    }
}

#[test]
fn a_carousel_that_was_not_made_to_rotate_never_does() {
    let slides = rows("A, B, C");
    let mut carousel = carousel(1, Edge::Wrap);
    carousel.resume(Pause::Offscreen, 0.0);
    carousel.set_playing(true, 0.0);
    assert!(!carousel.playing());
    assert_eq!((carousel.interval(), carousel.next_wake()), (None, None));
    assert_eq!(carousel.tick(&slides, 100.0), None);
}

#[test]
fn a_zero_interval_changes_nothing() {
    let slides = rows("A, B, C");
    let mut still = carousel(1, Edge::Clamp).rotating(Duration::ZERO);
    still.resume(Pause::Offscreen, 0.0);
    assert_eq!((still.interval(), still.next_wake()), (None, None));
    assert_eq!(still.tick(&slides, 0.0), None);
    let mut kept = rotating(Edge::Clamp).rotating(Duration::ZERO);
    assert_eq!(kept.interval(), Some(Duration::from_secs(5)));
    let _ = kept.tick(&slides, 5.0);
    assert_eq!(kept.tick(&slides, 5.0), None, "one turn at a time");
}

#[test]
fn a_new_interval_keeps_the_pauses_and_the_time_left() {
    let slides = rows("A, B, C");
    let mut carousel = rotating(Edge::Clamp);
    carousel.pause(Pause::Hover, 2.0);
    let mut carousel = carousel.rotating(Duration::from_secs(7));
    assert_eq!(carousel.next_wake(), None, "the pointer is still over it");
    carousel.resume(Pause::Hover, 10.0);
    assert_eq!(carousel.next_wake(), Some(13.0), "the old page's 3 seconds");
    let _ = carousel.tick(&slides, 13.0);
    assert_eq!(carousel.next_wake(), Some(20.0));
    carousel.set_playing(false, 14.0);
    let carousel = carousel.rotating(Duration::from_secs(4));
    assert!(!carousel.playing(), "stopped stays stopped");
}

#[test]
fn a_clock_set_back_holds_a_page_for_an_interval_at_most() {
    let mut carousel = carousel(1, Edge::Clamp).rotating(Duration::from_secs(5));
    carousel.resume(Pause::Offscreen, 100.0);
    assert_eq!(carousel.next_wake(), Some(105.0));
    carousel.pause(Pause::Hover, 0.0);
    carousel.resume(Pause::Hover, 1.0);
    assert_eq!(carousel.next_wake(), Some(6.0));
}
