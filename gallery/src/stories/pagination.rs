use std::num::NonZeroUsize;

use rune::{Color, Cx, El, Tx, col, row, text};
use rune_ui_behaviors::Pagination;
use rune_ui_behaviors::testing::{ExpectedPageList, PaginationPattern, Pattern};
use ui_behaviors::pagination::{PageStep, page_count};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

const ORDERS: usize = 47;
const PER_PAGE: NonZeroUsize = NonZeroUsize::new(5).unwrap();
const CITIES: [&str; 6] = ["Lisbon", "Oslo", "Quito", "Nairobi", "Osaka", "Turin"];

/// Each step with its glyph and the name a reader hears.
const STEPS: [(PageStep, &str, &str); 4] = [
    (PageStep::First, "«", "First page"),
    (PageStep::Previous, "‹", "Previous page"),
    (PageStep::Next, "›", "Next page"),
    (PageStep::Last, "»", "Last page"),
];

/// What the checker expects the list to hold on a few of the ten pages.
const LISTS: [(usize, &[usize]); 3] = [
    (8, &[1, 6, 7, 8, 9, 10]),
    (5, &[1, 4, 5, 6, 10]),
    (1, &[1, 2, 3, 4, 5, 10]),
];

pub struct PaginationStory {
    page: usize,
    changes: usize,
    default_presses: usize,
    slot: Slot,
}

staged!(PaginationStory);

/// A page or a step, as wide as a gap, so that nothing moves as the page does.
fn cell(p: Pal, words: &str, current: bool, disabled: bool) -> El {
    let (ink, fill) = match (current, disabled) {
        (true, _) => (p.on_accent, p.accent),
        (false, true) => (p.faint, Color::TRANSPARENT),
        (false, false) => (p.text, Color::TRANSPARENT),
    };
    let cell = row()
        .size(34.0, look::CONTROL)
        .center()
        .radius(look::RADIUS)
        .fill(fill)
        .focus_ring(2.0, 2.0, p.accent)
        .child(
            text(words.to_owned())
                .font(look::BODY)
                .color(ink)
                .a11y_hidden(),
        );
    match current || disabled {
        true => cell,
        false => cell.hover(p.hover).press(p.press),
    }
}

fn pagination(p: Pal) -> Pagination<PaginationStory> {
    let pagination = Pagination::new("orders")
        .list(|_| row().gap(4.0).center_y())
        .page(
            |_, page| format!("Page {page}"),
            move |_, view| cell(p, &view.page.to_string(), view.current, view.disabled),
        )
        .gap(move |_, _| cell(p, "…", false, true))
        .on_change(|s: &mut PaginationStory, page, _: &mut Tx| {
            s.page = page;
            s.changes += 1;
        });
    STEPS
        .into_iter()
        .fold(pagination, |all, (step, glyph, name)| {
            all.step(step, name, move |_, view| {
                cell(p, glyph, false, view.disabled)
            })
        })
}

fn orders(p: Pal, page: usize) -> El {
    let per_page = PER_PAGE.get();
    let first = (page - 1) * per_page;
    let rows = (first..(first + per_page).min(ORDERS)).map(|at| {
        let city = CITIES[at * 5 % CITIES.len()];
        row()
            .h(look::ROW)
            .px(10.0)
            .center_y()
            .justify_between()
            .child(look::label(p, &format!("Order {}", 1001 + at)))
            .child(text(city).font(look::BODY).color(p.muted))
    });
    look::surface(p)
        .w(414.0)
        .h(per_page as f32 * (look::ROW + 1.0) + 7.0)
        .children(rows)
}

fn view(s: &PaginationStory, cx: &mut Cx<PaginationStory>) -> El {
    let p = look::pal(cx);
    let pages = page_count(ORDERS, PER_PAGE).get();
    look::page(p, "Pagination", "Tab visits every page and step. Enter, Space and a press go to the page, and focus stays. The steps never move, and at the ends they read disabled and keep focus. A screen reader hears which page is current and never hears the ellipses.")
        .child(row().child(look::stop::<PaginationStory>(p, "before", "Before")))
        .child(
            col()
                .gap(10.0)
                .child(orders(p, s.page))
                .child(row().child(pagination(p).view(s, cx, "Orders pages", s.page, pages))),
        )
        .child(
            row()
                .gap(14.0)
                .child(look::stop::<PaginationStory>(p, "after", "After"))
                .child(
                    look::button(p, &format!("Default button, pressed {}", s.default_presses))
                        .key("default")
                        .role("button")
                        .label(s.default_presses.to_string())
                        .default_button()
                        .on_press(|s: &mut PaginationStory| s.default_presses += 1),
                ),
        )
        .child(look::readouts().child(look::readout(p, "changes", "Pages gone to", s.changes)))
}

fn pattern(s: &PaginationStory) -> Pattern {
    let name = |step| {
        let mut steps = STEPS.iter().filter(|(added, ..)| *added == step);
        steps.next().map(|(_, _, name)| (*name).to_owned())
    };
    let mut lists = LISTS.to_vec();
    lists.sort_by_key(|(page, _)| *page != s.page);
    let lists = lists.into_iter().map(|(page, shown)| ExpectedPageList {
        page,
        shown: shown.to_vec(),
    });
    Pattern::Pagination(Box::new(PaginationPattern {
        pagination_key: "orders".into(),
        name: "Orders pages".into(),
        pages: (1..=10).map(|page| format!("Page {page}")).collect(),
        first: name(PageStep::First),
        previous: name(PageStep::Previous),
        next: name(PageStep::Next),
        last: name(PageStep::Last),
        lists: lists.collect(),
        before_key: "before".into(),
        after_key: "after".into(),
        changes_key: "changes".into(),
        default_button_key: "default".into(),
    }))
}

const RESULTS: &[Step] = &[
    Step::key(Press::Tab, "Shift Tab onto Last page").shift(),
    Step::key(Press::Tab, "Shift Tab onto Next page").shift(),
    Step::key(Press::Enter, "Enter goes to page 9"),
    Step::key(Press::Enter, "Page 10: Next is disabled and keeps focus"),
    Step::key(Press::Enter, "Enter there does nothing"),
    Step::key(Press::Tab, "Shift Tab onto page 10").shift(),
    Step::key(Press::Tab, "Page 9").shift(),
    Step::key(Press::Tab, "Page 8").shift(),
    Step::key(Press::Tab, "Page 7").shift(),
    Step::key(Press::Tab, "Page 6").shift(),
    Step::key(Press::Space, "Space goes to page 6, and focus stays on it"),
    Step::key(Press::Tab, "Shift Tab onto page 5").shift(),
];

pub static DEF: Def<PaginationStory> = Def {
    path: "Navigation/Pagination",
    init: || PaginationStory {
        page: 8,
        changes: 0,
        default_presses: 0,
        slot: Slot::default(),
    },
    view,
    poll: None,
    size: (640.0, 480.0),
    widget: "orders",
    variants: &[Variant {
        name: "Results",
        apply: |_| {},
        start: "after",
        script: RESULTS,
        pattern: Some(pattern),
    }],
};
