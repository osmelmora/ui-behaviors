//! Pagination: which page numbers to show for the current page, where the gaps go, and where
//! First, Previous, Next and Last lead.
//!
//! A port of `pagination-range.ts` and of the steps in `pagination.ts` in vercel-labs/ui. It is
//! plain functions over the page the app holds: pages count from 1, and a page outside the range
//! is brought into it.
//!
//! The list has the same length on every page of a given count, so controls drawn at one width
//! never move under the pointer while paging. A gap that would hide one page shows that page
//! instead.
//!
//! # Example
//!
//! ```
//! use std::num::NonZeroUsize;
//! use ui_behaviors::pagination::{GapSide, PageItem, PageRange, PageStep, page_count};
//!
//! // 95 results, 10 to a page.
//! let pages = page_count(95, NonZeroUsize::new(10).unwrap()).get();
//! assert_eq!(pages, 10);
//!
//! // 1 … 4 5 6 … 10
//! assert_eq!(
//!     PageRange::default().items(5, pages),
//!     [
//!         PageItem::Page(1),
//!         PageItem::Gap(GapSide::Start),
//!         PageItem::Page(4),
//!         PageItem::Page(5),
//!         PageItem::Page(6),
//!         PageItem::Gap(GapSide::End),
//!         PageItem::Page(10),
//!     ]
//! );
//!
//! // Next leads to page 6, and nowhere on the last page.
//! assert_eq!(PageStep::Next.target(5, pages), Some(6));
//! assert_eq!(PageStep::Next.target(10, pages), None);
//! ```
//!
//! # Where this differs from vercel-labs/ui
//!
//! - Every count is a `usize`, so the source's rules for fractions, negative numbers and values
//!   that aren't numbers have nothing to do. A page size of 0 doesn't compile.
//! - The page is the app's. There is no state here, and so no default page, controller or
//!   cancelable change.

use std::num::NonZeroUsize;

/// One entry of the page list, from [`PageRange::items`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PageItem {
    /// A page number, from 1.
    Page(usize),
    /// Two or more pages left out.
    Gap(GapSide),
}

/// Which gap: the one before the current page and its neighbors, or the one after.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GapSide {
    /// Between the first pages and the current page.
    Start,
    /// Between the current page and the last pages.
    End,
}

/// How many pages the list shows around the current page and at the ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PageRange {
    /// How many pages show on each side of the current one. Default: 1.
    pub siblings: usize,
    /// How many pages always show at each end. Default: 1.
    pub boundaries: usize,
}

impl Default for PageRange {
    fn default() -> Self {
        PageRange {
            siblings: 1,
            boundaries: 1,
        }
    }
}

impl PageRange {
    /// The pages to show out of `pages` while `page` is the current one, with a
    /// [`PageItem::Gap`] for each run of pages left out. It has the same length for every `page`.
    /// Empty when there are no pages.
    ///
    /// It holds `2 × (siblings + boundaries) + 3` items, or `pages` when that is fewer, the sum
    /// saturating at `usize::MAX`. All of them are allocated at once, so a range and a page count
    /// both in the billions can't be allocated, and the allocation fails as any `Vec`'s does.
    pub fn items(&self, page: usize, pages: usize) -> Vec<PageItem> {
        let (around, ends) = (self.siblings, self.boundaries);
        // Both ends, the current page with its siblings, and two gaps.
        let slots = ends
            .saturating_add(around)
            .saturating_mul(2)
            .saturating_add(3);
        if pages <= slots {
            return (1..=pages).map(PageItem::Page).collect();
        }
        // The window around the current page slides to stay clear of the ends, so the length
        // never changes. There are more pages than slots, so nothing below overflows.
        let start = clamp_page(page, pages)
            .saturating_sub(around)
            .max(ends + 2)
            .min(pages - ends - 1 - 2 * around);
        let end = start + 2 * around;
        let before = match start == ends + 2 {
            true => PageItem::Page(ends + 1),
            false => PageItem::Gap(GapSide::Start),
        };
        let after = match end == pages - ends - 1 {
            true => PageItem::Page(pages - ends),
            false => PageItem::Gap(GapSide::End),
        };
        let mut items = Vec::with_capacity(slots);
        items.extend((1..=ends).map(PageItem::Page));
        items.push(before);
        items.extend((start..=end).map(PageItem::Page));
        items.push(after);
        items.extend((pages - ends..pages).map(|below| PageItem::Page(below + 1)));
        items
    }
}

/// A control that leads to another page from the current one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PageStep {
    /// To the first page.
    First,
    /// To the page before.
    Previous,
    /// To the page after.
    Next,
    /// To the last page.
    Last,
}

impl PageStep {
    /// The page it leads to from `page` out of `pages`, or `None` at the end it goes to, where
    /// it does nothing.
    pub fn target(self, page: usize, pages: usize) -> Option<usize> {
        let page = clamp_page(page, pages);
        let last = pages.max(1);
        let (target, at_end) = match self {
            PageStep::First => (1, page == 1),
            PageStep::Previous => (page - 1, page == 1),
            PageStep::Next => (page.saturating_add(1), page == last),
            PageStep::Last => (last, page == last),
        };
        (!at_end).then_some(target)
    }
}

/// `page` brought within 1 and `pages`. 1 when there are no pages.
pub fn clamp_page(page: usize, pages: usize) -> usize {
    page.clamp(1, pages.max(1))
}

/// How many pages `items` fill, `per_page` to a page. Never less than 1, so an empty list is one
/// empty page.
pub fn page_count(items: usize, per_page: NonZeroUsize) -> NonZeroUsize {
    NonZeroUsize::new(items.div_ceil(per_page.get())).unwrap_or(NonZeroUsize::MIN)
}
