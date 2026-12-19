use std::num::NonZeroUsize;

use ui_behaviors::pagination::{GapSide, PageItem, PageRange, PageStep, clamp_page, page_count};

fn range(siblings: usize, boundaries: usize) -> PageRange {
    PageRange {
        siblings,
        boundaries,
    }
}

/// The list as a reader sees it, such as "1 … 4 5 6 … 10".
fn shown(range: PageRange, page: usize, pages: usize) -> String {
    let words = range.items(page, pages).into_iter().map(|item| match item {
        PageItem::Page(page) => page.to_string(),
        PageItem::Gap(_) => "…".to_owned(),
    });
    words.collect::<Vec<_>>().join(" ")
}

#[test]
fn it_shows_the_ends_and_the_pages_around_the_current_one() {
    let one = PageRange::default();
    for (page, list) in [
        (1, "1 2 3 4 5 … 10"),
        (2, "1 2 3 4 5 … 10"),
        (3, "1 2 3 4 5 … 10"),
        (4, "1 2 3 4 5 … 10"),
        (5, "1 … 4 5 6 … 10"),
        (6, "1 … 5 6 7 … 10"),
        (7, "1 … 6 7 8 9 10"),
        (8, "1 … 6 7 8 9 10"),
        (9, "1 … 6 7 8 9 10"),
        (10, "1 … 6 7 8 9 10"),
    ] {
        assert_eq!(shown(one, page, 10), list, "page {page}");
    }
}

#[test]
fn siblings_and_boundaries_widen_or_narrow_it() {
    assert_eq!(shown(range(2, 2), 10, 20), "1 2 … 8 9 10 11 12 … 19 20");
    assert_eq!(shown(range(0, 1), 5, 10), "1 … 5 … 10");
    assert_eq!(shown(range(1, 0), 5, 10), "… 4 5 6 …");
    assert_eq!(shown(range(1, 0), 1, 10), "1 2 3 4 …");
    assert_eq!(shown(range(0, 0), 5, 10), "… 5 …");
    assert_eq!(shown(range(0, 0), 10, 10), "… 9 10");
}

#[test]
fn few_enough_pages_all_show() {
    let one = PageRange::default();
    assert_eq!(shown(one, 1, 1), "1");
    assert_eq!(shown(one, 4, 7), "1 2 3 4 5 6 7");
    assert_eq!(shown(one, 4, 8), "1 2 3 4 5 … 8");
    assert_eq!(one.items(1, 0), []);
}

#[test]
fn each_gap_says_which_side_of_the_current_page_it_is_on() {
    let gaps = |page| {
        let items = PageRange::default().items(page, 10).into_iter();
        items
            .filter(|item| matches!(item, PageItem::Gap(_)))
            .collect::<Vec<_>>()
    };
    let (start, end) = (PageItem::Gap(GapSide::Start), PageItem::Gap(GapSide::End));
    assert_eq!(gaps(1), [end]);
    assert_eq!(gaps(5), [start, end]);
    assert_eq!(gaps(10), [start]);
}

#[test]
fn on_every_page_the_length_holds_and_no_gap_hides_one_page() {
    for siblings in 0..=3 {
        for boundaries in 0..=3 {
            for pages in 1..=40 {
                // Both ends, the current page with its siblings, and two gaps.
                let length = pages.min(2 * boundaries + 2 * siblings + 3);
                for page in 1..=pages {
                    let at = format!("{siblings} {boundaries}: page {page} of {pages}");
                    let items = range(siblings, boundaries).items(page, pages);
                    assert_eq!(items.len(), length, "{at}");
                    let mut next = 1;
                    let mut gap = false;
                    for item in items {
                        let PageItem::Page(shown) = item else {
                            assert!(!gap, "{at}: two gaps in a row");
                            gap = true;
                            continue;
                        };
                        match gap {
                            true => assert!(shown >= next + 2, "{at}: a gap before {shown}"),
                            false => assert_eq!(shown, next, "{at}"),
                        }
                        (next, gap) = (shown + 1, false);
                    }
                    match gap {
                        true => assert!(next < pages, "{at}: a gap at the end"),
                        false => assert_eq!(next, pages + 1, "{at}: the last page shows"),
                    }
                    let near = page.saturating_sub(siblings).max(1)..=(page + siblings).min(pages);
                    let end = boundaries.min(pages);
                    let ends = (1..=end).chain(pages + 1 - end..=pages);
                    let items = range(siblings, boundaries).items(page, pages);
                    for must in near.chain(ends) {
                        assert!(items.contains(&PageItem::Page(must)), "{at}: {must} shows");
                    }
                }
            }
        }
    }
}

#[test]
fn a_page_outside_the_range_is_the_nearest_one() {
    let one = PageRange::default();
    assert_eq!(one.items(0, 10), one.items(1, 10));
    assert_eq!(one.items(99, 10), one.items(10, 10));
    for (page, pages, clamped) in [
        (0, 10, 1),
        (1, 10, 1),
        (7, 10, 7),
        (11, 10, 10),
        (5, 0, 1),
        (0, 0, 1),
    ] {
        assert_eq!(clamp_page(page, pages), clamped, "{page} of {pages}");
    }
}

#[test]
fn the_largest_counts_do_not_overflow() {
    const MAX: usize = usize::MAX;
    for wide in [range(MAX, 1), range(1, MAX), range(MAX, MAX)] {
        assert_eq!(shown(wide, 2, 3), "1 2 3");
    }
    let last = [PageItem::Page(MAX - 1), PageItem::Page(MAX)];
    assert!(PageRange::default().items(MAX, MAX).ends_with(&last));
    assert!(range(1, 0).items(MAX, MAX).ends_with(&last));
    assert_eq!(PageStep::Next.target(MAX, MAX), None);
    assert_eq!(PageStep::Next.target(MAX - 1, MAX), Some(MAX));
}

#[test]
fn a_step_leads_one_page_on_or_to_an_end_and_nowhere_at_its_own() {
    use PageStep::{First, Last, Next, Previous};
    for (page, pages, targets) in [
        (1, 10, [None, None, Some(2), Some(10)]),
        (5, 10, [Some(1), Some(4), Some(6), Some(10)]),
        (10, 10, [Some(1), Some(9), None, None]),
        (1, 1, [None; 4]),
        (1, 0, [None; 4]),
        (99, 10, [Some(1), Some(9), None, None]),
        (0, 10, [None, None, Some(2), Some(10)]),
    ] {
        let led = [First, Previous, Next, Last].map(|step| step.target(page, pages));
        assert_eq!(led, targets, "page {page} of {pages}");
    }
}

#[test]
fn the_items_fill_whole_pages_and_an_empty_list_is_one() {
    let ten = NonZeroUsize::new(10).unwrap();
    for (items, pages) in [(0, 1), (1, 1), (10, 1), (11, 2), (95, 10), (100, 10)] {
        assert_eq!(page_count(items, ten).get(), pages, "{items} items");
    }
    assert_eq!(page_count(usize::MAX, NonZeroUsize::MIN).get(), usize::MAX);
}
