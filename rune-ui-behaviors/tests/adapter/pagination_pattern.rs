use rune::{Current, Cx, El, Env, Key, KeyEvent, Runtime, Tx, col, el, row, text};
use rune_ui_behaviors::Pagination;
use rune_ui_behaviors::testing::{
    ExpectedPageList, PaginationPattern, Pattern, PatternError, check_pattern,
};
use ui_behaviors::pagination::{PageItem, PageRange, PageStep};

#[derive(Clone, Copy)]
struct Config {
    pages: usize,
    range: PageRange,
    steps: &'static [PageStep],
    /// Each page described, and the pages its list holds. The first is where it starts.
    lists: &'static [(usize, &'static [usize])],
}

const RESULTS: Config = Config {
    pages: 10,
    range: PageRange {
        siblings: 1,
        boundaries: 1,
    },
    steps: &[
        PageStep::First,
        PageStep::Previous,
        PageStep::Next,
        PageStep::Last,
    ],
    lists: &[
        (1, &[1, 2, 3, 4, 5, 10]),
        (5, &[1, 4, 5, 6, 10]),
        (10, &[1, 6, 7, 8, 9, 10]),
    ],
};

/// What a hand-written pagination gets wrong.
#[derive(Clone, Copy, PartialEq)]
enum NegativeControl {
    LandmarkUnnamed,
    ListWithoutRole,
    ItemsWithoutRole,
    /// The ellipsis reads as an item of its own.
    GapItemRead,
    /// The ellipsis reads in the item of the page before it.
    GapTextRead,
    /// A gap is narrower than a page, so the steps move with the page.
    GapNarrow,
    CurrentMissing,
    /// Page 2 reads as the current page as well.
    CurrentDoubled,
    /// A step at its end doesn't say that it is disabled.
    EndStepEnabled,
    /// A step at its end says that it is disabled and goes to the other end.
    EndStepWraps,
    /// A step at its end is no Tab stop.
    EndStepSkipped,
    /// The app is told of the page it shows.
    CurrentPageTold,
    /// Each page is keyed by its place in the list.
    KeyedByPlace,
    /// Return on a button goes to the window's default button.
    ReturnPassedOn,
    /// The list for page 2.
    PageTwoLists(&'static [usize]),
    /// Focus drops after assistive technology's Click, and stays after the other presses.
    AssistiveClickBlurs,
    /// The list reads as the current page too.
    CurrentOnList,
}

#[derive(Clone, Copy, PartialEq)]
enum Kit {
    Adapter,
    HandWritten(Option<NegativeControl>),
}

struct App {
    config: Config,
    kit: Kit,
    page: usize,
    changes: usize,
    default_presses: usize,
}

const STEPS: [(PageStep, &str); 4] = [
    (PageStep::First, "First page"),
    (PageStep::Previous, "Previous page"),
    (PageStep::Next, "Next page"),
    (PageStep::Last, "Last page"),
];

fn steps(c: &Config) -> impl Iterator<Item = (PageStep, &'static str)> {
    let added = c.steps;
    STEPS
        .into_iter()
        .filter(move |(step, _)| added.contains(step))
}

fn cell(words: impl Into<String>) -> El {
    row().size(32.0, 24.0).center().child(text(words.into()))
}

fn with_the_adapter(s: &App, cx: &mut Cx<App>) -> El {
    let mut pagination = Pagination::new("results")
        .range(s.config.range)
        .page(
            |_, page| format!("Page {page}"),
            |_, view| cell(view.page.to_string()),
        )
        .gap(|_, _| cell("…"))
        .on_change(|s: &mut App, page, _: &mut Tx| {
            s.page = page;
            s.changes += 1;
        });
    for (step, name) in steps(&s.config) {
        pagination = pagination.step(step, name, |_, _| cell("›"));
    }
    pagination.view(s, cx, "Results pages", s.page, s.config.pages)
}

fn by_hand(s: &App, broken: Option<NegativeControl>) -> El {
    let is = |control| broken == Some(control);
    let blurs = is(NegativeControl::AssistiveClickBlurs);
    let (page, pages) = (s.page, s.config.pages);
    let item = |key: String, child: El| {
        let item = el().key(key).child(child);
        match is(NegativeControl::ItemsWithoutRole) {
            true => item,
            false => item.role("listitem"),
        }
    };
    let button = |key: String, name: String, to: usize, tells: bool| {
        let button = cell("·")
            .key(key)
            .role("button")
            .label(name)
            .focusable(true)
            .on_press(move |s: &mut App, tx: &mut Tx| {
                let assistive = !tx.by_keys() && tx.press_point().is_none();
                if assistive && blurs {
                    tx.blur();
                }
                if tells {
                    s.page = to;
                    s.changes += 1;
                }
            });
        match is(NegativeControl::ReturnPassedOn) {
            true => button,
            false => button.press_on_return(),
        }
    };
    let step = |(step, name): (PageStep, &str)| {
        let to = step.target(page, pages);
        let wraps = is(NegativeControl::EndStepWraps);
        let end = match step {
            PageStep::First | PageStep::Previous => pages,
            PageStep::Next | PageStep::Last => 1,
        };
        let at_end = to.is_none();
        let button = button(
            format!("hand/{name}"),
            name.to_owned(),
            to.unwrap_or(page),
            !at_end,
        )
        .aria_disabled(at_end && !is(NegativeControl::EndStepEnabled));
        // Rune runs no press on a disabled button, so the one that wraps hears the key itself.
        let button = match at_end && wraps {
            true => button.on_key(move |s: &mut App, ev: &KeyEvent, _: &mut Tx| {
                let enter = ev.key == Key::Enter;
                if enter {
                    s.page = end;
                    s.changes += 1;
                }
                enter
            }),
            false => button,
        };
        let button = match at_end && is(NegativeControl::EndStepSkipped) {
            true => button.tab_index(-1),
            false => button,
        };
        item(format!("hand/item/{name}"), button)
    };
    let gap = |place: usize| {
        let width = if is(NegativeControl::GapNarrow) {
            16.0
        } else {
            32.0
        };
        let gap = item(
            format!("hand/gap/{place}"),
            row().size(width, 24.0).center().child(text("…")),
        );
        match is(NegativeControl::GapItemRead) {
            true => gap,
            false => gap.a11y_hidden(),
        }
    };
    let items = match broken {
        Some(NegativeControl::PageTwoLists(list)) if page == 2 => {
            list.iter().copied().map(PageItem::Page).collect()
        }
        _ => s.config.range.items(page, pages),
    };
    let entries = items.into_iter().enumerate().map(|(place, entry)| {
        let PageItem::Page(to) = entry else {
            return gap(place);
        };
        let key = if is(NegativeControl::KeyedByPlace) {
            place
        } else {
            to
        };
        let button = button(
            format!("hand/page/{key}"),
            format!("Page {to}"),
            to,
            to != page || is(NegativeControl::CurrentPageTold),
        );
        let current = to == page && !is(NegativeControl::CurrentMissing)
            || to == 2 && is(NegativeControl::CurrentDoubled);
        let button = match current {
            true => button.current(Current::Page),
            false => button,
        };
        let item = item(format!("hand/item/{key}"), button);
        match to == 1 && is(NegativeControl::GapTextRead) {
            true => item.child(text("…")),
            false => item,
        }
    });
    let (before, after): (Vec<_>, Vec<_>) = steps(&s.config)
        .partition(|(step, _)| matches!(step, PageStep::First | PageStep::Previous));
    let list = row()
        .key("hand/list")
        .instant_changes()
        .children(before.into_iter().map(step))
        .children(entries)
        .children(after.into_iter().map(step));
    let list = match is(NegativeControl::ListWithoutRole) {
        true => list,
        false => list.role("list"),
    };
    let list = match is(NegativeControl::CurrentOnList) {
        true => list.current(Current::Page),
        false => list,
    };
    let landmark = el().key("results").role("navigation").child(list);
    match is(NegativeControl::LandmarkUnnamed) {
        true => landmark,
        false => landmark.label("Results pages"),
    }
}

fn stop(key: &'static str) -> El {
    el().key(key)
        .role("button")
        .label(key)
        .focusable(true)
        .size(80.0, 24.0)
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let pagination = match s.kit {
        Kit::Adapter => with_the_adapter(s, cx),
        Kit::HandWritten(broken) => by_hand(s, broken),
    };
    col()
        .child(stop("before"))
        .child(pagination)
        .child(stop("after"))
        .child(
            el().key("changes")
                .role("status")
                .label(s.changes.to_string())
                .size(80.0, 24.0),
        )
        .child(
            el().key("default")
                .role("button")
                .label(s.default_presses.to_string())
                .size(80.0, 24.0)
                .default_button()
                .on_press(|s: &mut App, _: &mut Tx| s.default_presses += 1),
        )
}

fn check(config: Config, kit: Kit) -> Result<usize, PatternError> {
    let app = App {
        config,
        kit,
        page: config.lists[0].0,
        changes: 0,
        default_presses: 0,
    };
    let mut rt = Runtime::new(app, view, (640.0, 320.0), Env::default());
    rt.frame(0.0);
    let name = |step: PageStep| {
        let mut steps = steps(&config).filter(|(added, _)| *added == step);
        steps.next().map(|(_, name)| name.to_owned())
    };
    let lists = config.lists.iter().map(|(page, shown)| ExpectedPageList {
        page: *page,
        shown: shown.to_vec(),
    });
    let pattern = PaginationPattern {
        pagination_key: "results".into(),
        name: "Results pages".into(),
        pages: (1..=config.pages).map(|n| format!("Page {n}")).collect(),
        first: name(PageStep::First),
        previous: name(PageStep::Previous),
        next: name(PageStep::Next),
        last: name(PageStep::Last),
        lists: lists.collect(),
        before_key: "before".into(),
        after_key: "after".into(),
        changes_key: "changes".into(),
        default_button_key: "default".into(),
    };
    check_pattern(&mut rt, Pattern::Pagination(Box::new(pattern))).map(|report| report.assertions)
}

#[test]
fn ten_pages_with_every_step() {
    let adapter = check(RESULTS, Kit::Adapter).expect("the adapter passes");
    let by_hand = check(RESULTS, Kit::HandWritten(None)).expect("a hand-written one passes");
    assert!(adapter > 1000, "{adapter} assertions");
    assert_eq!(adapter, by_hand);
}

#[test]
fn three_pages_with_previous_and_next_alone() {
    let few = Config {
        pages: 3,
        steps: &[PageStep::Previous, PageStep::Next],
        lists: &[(2, &[1, 2, 3]), (1, &[1, 2, 3]), (3, &[1, 2, 3])],
        ..RESULTS
    };
    check(few, Kit::Adapter).expect("the adapter passes");
}

#[test]
fn twenty_pages_with_no_page_held_at_the_ends() {
    let many = Config {
        pages: 20,
        range: PageRange {
            siblings: 1,
            boundaries: 0,
        },
        lists: &[(20, &[17, 18, 19, 20]), (4, &[3, 4, 5]), (3, &[1, 2, 3, 4])],
        ..RESULTS
    };
    check(many, Kit::Adapter).expect("the adapter passes");
}

#[test]
fn a_page_reached_back_only_through_first_passes() {
    // From page 6, the way back to page 5 is First and then Next four times.
    let one_at_a_time = Config {
        range: PageRange {
            siblings: 0,
            boundaries: 0,
        },
        steps: &[PageStep::First, PageStep::Next],
        lists: &[(5, &[5])],
        ..RESULTS
    };
    check(one_at_a_time, Kit::Adapter).expect("the adapter passes");
}

#[test]
fn one_page_goes_nowhere() {
    let one = Config {
        pages: 1,
        lists: &[(1, &[1])],
        ..RESULTS
    };
    check(one, Kit::Adapter).expect("the adapter passes");
}

#[test]
fn each_mistake_fails_at_its_own_step() {
    let start = "start: the buttons (name, current page, disabled, offers a click)";
    let told = "page 1: Enter on Page 1: times the app was told of a new page";
    for (broken, fails_at) in [
        (
            NegativeControl::LandmarkUnnamed,
            "start: the landmark's role and name",
        ),
        (NegativeControl::ListWithoutRole, "start: one list"),
        (
            NegativeControl::ItemsWithoutRole,
            "start: each item of the list is a list item with one button",
        ),
        (
            NegativeControl::GapItemRead,
            "start: each item of the list is a list item with one button",
        ),
        (
            NegativeControl::GapTextRead,
            "start: nothing reads outside the buttons, such as a gap",
        ),
        (
            NegativeControl::GapNarrow,
            "page 1: Enter on Page 5: the list and the steps lie where they did",
        ),
        (NegativeControl::CurrentMissing, start),
        (NegativeControl::CurrentDoubled, start),
        (NegativeControl::EndStepEnabled, start),
        (
            NegativeControl::EndStepWraps,
            "page 1: Enter on First page: the buttons (name, current page, disabled, offers a \
             click)",
        ),
        (
            NegativeControl::EndStepSkipped,
            "page 1: Tab to hand/First page: focus and its ring",
        ),
        (NegativeControl::CurrentPageTold, told),
        (
            NegativeControl::KeyedByPlace,
            "page 1: Enter on Page 5: focus and its ring",
        ),
        (
            NegativeControl::ReturnPassedOn,
            "page 1: Enter on First page: default button presses",
        ),
        (
            NegativeControl::PageTwoLists(&[1, 3, 4, 5, 10]),
            "page 1: Enter on Page 2: the list holds the current page",
        ),
        (
            NegativeControl::PageTwoLists(&[1, 2, 4, 5, 6, 10]),
            "page 1: Enter on Page 2: pages in order, and no gap where one page is left out",
        ),
    ] {
        let failed = check(RESULTS, Kit::HandWritten(Some(broken)));
        let Err(PatternError::Assertion { step, .. }) = &failed else {
            panic!("{fails_at}: {failed:?}");
        };
        assert_eq!(step, fails_at);
    }
}

#[test]
fn a_list_the_fixture_does_not_describe_right_fails() {
    let wrong = Config {
        lists: &[(1, &[1, 2, 3, 4, 10])],
        ..RESULTS
    };
    let failed = check(wrong, Kit::Adapter);
    let Err(PatternError::Assertion { step, .. }) = &failed else {
        panic!("{failed:?}");
    };
    assert!(step.starts_with("start: the buttons"), "{step}");
}

#[test]
fn focus_dropped_by_an_assistive_click_and_a_second_current_mark_fail() {
    let failed_at = |broken| match check(RESULTS, Kit::HandWritten(Some(broken))) {
        Err(PatternError::Assertion { step, .. }) => step,
        other => format!("{other:?}"),
    };
    assert_eq!(
        [
            failed_at(NegativeControl::AssistiveClickBlurs),
            failed_at(NegativeControl::CurrentOnList),
        ],
        [
            "page 1: AssistiveClick on Page 1: focus and its ring",
            "start: one node in the landmark reads as the current page",
        ]
    );
}
