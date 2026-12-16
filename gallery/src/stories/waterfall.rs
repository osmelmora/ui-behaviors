use std::borrow::Cow;
use std::cell::Cell;

use rune::{Color, Cx, Direction, El, KeyEvent, Tx, col, el, row, text};
use rune_ui_behaviors::testing::{ExpectedTreeItem, ExpectedTreeSelection, Pattern, TreePattern};
use rune_ui_behaviors::{RowHeight, Tree, TreeRowView, TreeState, lens};
use ui_behaviors::time_axis::{TimeRange, duration_text};
use ui_behaviors::tree::{Disclosure, Outline};
use ui_behaviors::{LayoutDirection, Tree as Pure};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

/// A request, named by the file it loads.
type File = &'static str;

struct Request {
    file: File,
    /// When it started and how long it took, in milliseconds. `None` when the browser blocked it.
    time: Option<(f64, f64)>,
    started: &'static [File],
}

const fn request(file: File, start: f64, duration: f64, started: &'static [File]) -> Request {
    Request {
        file,
        time: Some((start, duration)),
        started,
    }
}

const ROOTS: &[File] = &["index.html", "widget.html", "favicon.ico"];
const REQUESTS: &[Request] = &[
    request("index.html", 0.0, 180.0, &["app.css", "app.js", "ads.js"]),
    request("app.css", 190.0, 96.0, &[]),
    request("app.js", 192.0, 410.0, &["user.json", "avatar.png"]),
    request("user.json", 610.0, 240.0, &[]),
    request("avatar.png", 860.0, 150.0, &[]),
    Request {
        file: "ads.js",
        time: None,
        started: &[],
    },
    request("widget.html", 240.0, 160.0, &["widget.css", "widget.js"]),
    request("widget.css", 410.0, 80.0, &["inter.woff2"]),
    request("inter.woff2", 500.0, 220.0, &[]),
    request("widget.js", 412.0, 300.0, &[]),
    request("favicon.ico", 1039.0, 1.0, &[]),
];
const OPEN: [File; 2] = ["index.html", "app.js"];
/// When the page was ready, which a line marks across every row.
const READY: f64 = 620.0;

const SCOPE: &str = "requests";
const ROW: f32 = 24.0;
const PADDING: f32 = 4.0;
const NAMES: f32 = 170.0;
const TRACK: f32 = 360.0;
/// Wide enough to see, however short the request.
const SHORTEST_BAR: f32 = 2.0;
const MOST_TICKS: usize = 5;

fn find(file: File) -> &'static Request {
    (REQUESTS.iter().find(|r| r.file == file)).expect("a request of the page")
}

pub struct PageLoad;

impl Outline for PageLoad {
    type Key = File;
    fn children(&self, parent: Option<&File>) -> &[File] {
        parent.map_or(ROOTS, |file| find(file).started)
    }
    fn parent(&self, file: &File) -> Option<File> {
        let starter = REQUESTS.iter().find(|r| r.started.contains(file));
        starter.map(|r| r.file)
    }
    /// The file, so that typing finds it, then the times that the bar shows.
    fn label(&self, file: &File) -> Cow<'_, str> {
        let times = match find(file).time {
            Some((start, duration)) => format!(
                "starts at {}, lasts {}",
                duration_text(start),
                duration_text(duration)
            ),
            None => "blocked".to_owned(),
        };
        format!("{file}, {times}").into()
    }
    fn disabled(&self, file: &File) -> bool {
        find(file).time.is_none()
    }
}

fn axis_range() -> TimeRange {
    TimeRange::covering(REQUESTS.iter().filter_map(|r| r.time)).expect("a request with a time")
}

pub struct WaterfallStory {
    page: PageLoad,
    requests: TreeState<File>,
    dir: LayoutDirection,
    actions: usize,
    app_keys: usize,
    /// The count the view last showed. A key the app's handler counts and lets through
    /// commits no new view, so the poll asks for one when the two differ.
    shown_keys: Cell<usize>,
    slot: Slot,
}

staged!(WaterfallStory);

fn init() -> WaterfallStory {
    WaterfallStory {
        page: PageLoad,
        requests: Pure::single(false).with_expanded(OPEN).into(),
        dir: LayoutDirection::LeftToRight,
        actions: 0,
        app_keys: 0,
        shown_keys: Cell::new(0),
        slot: Slot::default(),
    }
}

fn requests() -> Tree<WaterfallStory, PageLoad> {
    Tree::new(
        SCOPE,
        lens!(WaterfallStory => page, requests),
        RowHeight::fixed(ROW).expect("a row height"),
    )
    .on_action(|s: &mut WaterfallStory, _, _: &mut Tx| s.actions += 1)
    .announce_disclosure(true)
}

/// The line at [`READY`], one piece in each row. The pieces meet, and scroll with the rows.
fn ready_line(p: Pal, range: TimeRange) -> El {
    el().absolute_frac(range.fraction(READY) as f32, 0.0)
        .w(1.0)
        .h(ROW)
        .fill(p.muted)
}

fn row_look(p: Pal, range: TimeRange, rtl: bool, r: &TreeRowView<'_, File>) -> El {
    let chevron = match r.disclosure {
        Disclosure::Leaf => "",
        Disclosure::Expanded => "▾",
        _ if rtl => "◂",
        _ => "▸",
    };
    let indicator = r.indicator(
        el().key(format!("chevron/{}", r.label))
            .w(16.0)
            .h(16.0)
            .center()
            .child(text(chevron).font(look::SMALL).color(p.muted)),
    );
    let name = row()
        .w(NAMES)
        .pl(4.0 + 16.0 * (r.level - 1) as f32)
        .gap(4.0)
        .center_y()
        .child(indicator)
        .child(
            text(*r.key)
                .font(look::BODY)
                .color(if r.disabled { p.faint } else { p.text }),
        );
    let bar = match find(r.key).time {
        Some((start, duration)) => {
            let (offset, length) = range.place(start, duration);
            // So that the shortest bar at the very end stays on the axis.
            let offset = (offset as f32).min(1.0 - SHORTEST_BAR / TRACK);
            el().key(format!("bar/{}", r.key))
                .absolute_frac(offset, 0.25)
                .w_frac(length as f32)
                .min_w(SHORTEST_BAR)
                .h_frac(0.5)
                .radius(3.0)
                .fill(p.accent)
        }
        None => text("blocked").font(look::SMALL).color(p.faint),
    };
    let track = row()
        .w(TRACK)
        .h(ROW)
        .center_y()
        .child(ready_line(p, range))
        .child(bar);
    let base = row()
        .w_full()
        .h(ROW)
        .center_y()
        .radius(4.0)
        .fill(if r.selected {
            p.accent_soft
        } else {
            Color::TRANSPARENT
        })
        .press(p.press)
        .child(name)
        .child(track);
    let base = match r.disabled {
        true => base,
        false => base.hover(p.hover),
    };
    match r.active {
        true => base.outline(2.0, -2.0, p.accent),
        false => base,
    }
}

/// The ruler over the bars. Each row says its own times, so a reader skips it.
fn axis(p: Pal, range: TimeRange) -> El {
    let ready = text("Page ready")
        .font(look::SMALL)
        .color(p.muted)
        .absolute_frac(range.fraction(READY) as f32, 0.0);
    let ticks = range.ticks(MOST_TICKS).into_iter().map(|tick| {
        row()
            .key(format!("tick/{}", tick.text))
            .absolute_frac(tick.fraction as f32, 0.0)
            .h_full()
            .gap(4.0)
            .center_y()
            .child(el().w(1.0).h_full().fill(p.line))
            // Its own direction, so that "0.2 sec" keeps its order in a right-to-left window.
            .child(
                text(tick.text)
                    .font(look::SMALL)
                    .color(p.muted)
                    .dir(Direction::Auto),
            )
    });
    col()
        .key("axis")
        .w(TRACK)
        .a11y_hidden()
        .child(el().w_full().h(18.0).child(ready))
        .child(el().w_full().h(18.0).children(ticks))
}

/// The selected request's times, beside the waterfall.
fn times(p: Pal, s: &WaterfallStory) -> El {
    let selected = s.requests.tree().selected(&s.page).pop();
    let request = selected.map(find);
    let lines = match request.and_then(|r| Some((r.file, r.time?))) {
        Some((file, (start, duration))) => vec![
            file.to_owned(),
            format!("Starts at {}", duration_text(start)),
            format!("Lasts {}", duration_text(duration)),
            format!("Ends at {}", duration_text(start + duration)),
        ],
        None => vec!["No request selected".to_owned()],
    };
    col()
        .key("times")
        .w(150.0)
        .gap(2.0)
        .children(lines.iter().map(|line| look::label(p, line)))
}

fn poll(s: &mut WaterfallStory, now: f64, tx: &mut Tx) -> bool {
    let counted = s.app_keys != s.shown_keys.get();
    requests().poll(s, now, tx) || counted
}

fn view(s: &WaterfallStory, cx: &mut Cx<WaterfallStory>) -> El {
    s.shown_keys.set(s.app_keys);
    let p = look::pal(cx);
    let range = axis_range();
    let rtl = s.dir == LayoutDirection::RightToLeft;
    let host = col()
        .w(NAMES + TRACK + 2.0 * PADDING)
        .h(REQUESTS.len() as f32 * ROW + 2.0 * PADDING)
        .padding(PADDING)
        .radius(look::RADIUS)
        .fill(p.surface)
        .outline(1.0, 0.0, p.line)
        .focus_ring(2.0, 2.0, p.accent);
    let tree = requests().row(move |_, r| row_look(p, range, rtl, r)).view(
        s,
        cx,
        host,
        "Page load",
        s.dir,
    );
    let waterfall = col()
        .gap(4.0)
        .child(row().px(PADDING).child(el().w(NAMES)).child(axis(p, range)))
        .child(
            col()
                .child(tree)
                .on_key(|s: &mut WaterfallStory, _: &KeyEvent, _: &mut Tx| {
                    s.app_keys += 1;
                    false
                }),
        );
    let note = format!(
        "Each row is a request, under the one that started it, and its bar shows when it ran. A \
         reader hears the times with the row's name. Enter or a press selects a row and shows its \
         times beside. The line marks when the page was ready, at {}.",
        duration_text(READY)
    );
    let page = look::page(p, "Waterfall", &note)
        .child(row().child(look::stop::<WaterfallStory>(p, "before", "Before")))
        .child(
            row().gap(24.0).child(waterfall).child(
                col()
                    .gap(12.0)
                    .child(row().child(look::stop::<WaterfallStory>(p, "after", "After")))
                    .child(times(p, s))
                    .child(look::readout(p, "actions", "Actions", s.actions))
                    .child(look::readout(p, "app-keys", "App keys", s.app_keys)),
            ),
        );
    page.dir(if rtl { Direction::Rtl } else { Direction::Ltr })
}

/// What a reader should hear, written out from the data above, so that the check doesn't take the
/// words from `ui-behaviors`.
fn heard() -> Vec<ExpectedTreeItem> {
    use ExpectedTreeItem as Item;
    let app = vec![
        Item::leaf("user.json, starts at 610 ms, lasts 240 ms"),
        Item::leaf("avatar.png, starts at 860 ms, lasts 150 ms"),
    ];
    let index = vec![
        Item::leaf("app.css, starts at 190 ms, lasts 96 ms"),
        Item::branch("app.js, starts at 192 ms, lasts 410 ms", true, app),
        Item::leaf("ads.js, blocked").disabled(),
    ];
    let font = vec![Item::leaf("inter.woff2, starts at 500 ms, lasts 220 ms")];
    let widget = vec![
        Item::branch("widget.css, starts at 410 ms, lasts 80 ms", false, font),
        Item::leaf("widget.js, starts at 412 ms, lasts 300 ms"),
    ];
    vec![
        Item::branch("index.html, starts at 0 ms, lasts 180 ms", true, index),
        Item::branch("widget.html, starts at 240 ms, lasts 160 ms", false, widget),
        Item::leaf("favicon.ico, starts at 1.04 sec, lasts 1 ms"),
    ]
}

fn pattern(s: &WaterfallStory) -> Pattern {
    Pattern::Tree(Box::new(TreePattern {
        tree_key: SCOPE.into(),
        name: "Page load".into(),
        before_key: "before".into(),
        after_key: "after".into(),
        items: heard(),
        selection: ExpectedTreeSelection::Single {
            follows_focus: false,
        },
        rtl: s.dir == LayoutDirection::RightToLeft,
        expand_on_press: true,
        announces_disclosure: true,
        indicator_prefix: "chevron/".into(),
        lazy: None,
        app_collapse: None,
        actions_key: "actions".into(),
        app_keys_key: "app-keys".into(),
    }))
}

const SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab into the waterfall"),
    Step::key(Press::Down, "Down to the styles, with their times"),
    Step::key(Press::Down, "Down to the script"),
    Step::key(Press::Right, "Right steps into what it started"),
    Step::key(Press::Enter, "Enter selects it and shows its times"),
    Step::key(Press::Text("w"), "Typing w jumps to the widget"),
    Step::key(Press::Right, "Right opens it"),
];

const RIGHT_TO_LEFT: &[Step] = &[
    Step::key(Press::Tab, "Tab into the waterfall"),
    Step::key(Press::Left, "Left steps into the page"),
    Step::key(Press::Down, "Down to the script"),
    Step::key(Press::Right, "Right closes it, right to left"),
    Step::key(Press::Enter, "Enter selects and opens it"),
];

pub static DEF: Def<WaterfallStory> = Def {
    path: "Lists/Waterfall",
    init,
    view,
    poll: Some(poll),
    size: (820.0, 560.0),
    widget: SCOPE,
    variants: &[
        Variant {
            name: "Page load",
            apply: |_| {},
            start: "before",
            script: SCRIPT,
            pattern: Some(pattern),
        },
        Variant {
            name: "Right to left",
            apply: |s| s.dir = LayoutDirection::RightToLeft,
            start: "before",
            script: RIGHT_TO_LEFT,
            pattern: Some(pattern),
        },
    ],
};
