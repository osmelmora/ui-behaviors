//! Every drag adapter in a scroll area whose content overflows, with the area's edge scrolling
//! turned on for pointer drags.

use crate::common;

use std::borrow::Cow;

use common::drive::{FRAME, center, rect};
use rune::{
    Cx, Direction, DragAutoScroll, El, Env, Key, KeyEvent, Mods, Runtime, ScrollSpec, TouchPhase,
    Tx, col, el, row,
};
use rune_ui_behaviors::{
    Area, AreaState, Lasso, LassoState, Move, Reorder, ReorderState, Resize, ResizeState, Spans,
    Transfer, TransferState, TreeReorder, TreeReorderState, lens,
};
use ui_behaviors::moving::Piece;
use ui_behaviors::number::Grid;
use ui_behaviors::reorder::Layout;
use ui_behaviors::resize::{Handle, Resizable};
use ui_behaviors::spans::{Axis, Ranged, Span};
use ui_behaviors::transfer::Lists;
use ui_behaviors::tree_reorder::NestedItem;
use ui_behaviors::{Item, LayoutDirection, Point, Rect, moving, resize, spans};

const ROWS: usize = 20;
const ROW: f32 = 40.0;
const CONTENT: f32 = ROWS as f32 * ROW;
const WIDTH: f32 = 200.0;
/// The scroll area, from 100 to 300 in the window.
const TOP: f32 = 100.0;
const BOTTOM: f32 = 300.0;
const FURTHEST: f32 = CONTENT - (BOTTOM - TOP);
/// Ten points inside the scroll area's bottom edge.
const NEAR_BOTTOM: f32 = BOTTOM - 10.0;
const MIDDLE: f32 = (TOP + BOTTOM) / 2.0;
/// Rune scrolls at 900 points a second at most. What a drag draws follows a frame later.
const A_FRAME_OF_SCROLLING: f32 = 900.0 * FRAME as f32 + 0.5;

#[derive(Clone)]
struct Thing {
    id: usize,
    name: String,
    at: Rect,
}

impl Item for Thing {
    type Key = usize;
    fn key(&self) -> usize {
        self.id
    }
    fn label(&self) -> &str {
        &self.name
    }
}

impl NestedItem for Thing {
    fn depth(&self) -> usize {
        0
    }
}

impl Piece for Thing {
    fn position(&self) -> Point {
        Point::new(self.at.x, self.at.y)
    }
}

impl Resizable for Thing {
    fn rect(&self) -> Rect {
        self.at
    }
}

impl Ranged for Thing {
    type Track = &'static str;
    fn span(&self) -> Span<&'static str> {
        Span::new("Day", self.at.y, self.at.y + self.at.h)
    }
}

struct OneList(Vec<Thing>);

impl Lists for OneList {
    type List = &'static str;
    type Items = Vec<Thing>;
    fn len(&self) -> usize {
        1
    }
    fn list(&self, _: usize) -> &'static str {
        "all"
    }
    fn items(&self, _: usize) -> &Vec<Thing> {
        &self.0
    }
    fn label(&self, _: usize) -> Cow<'_, str> {
        Cow::Borrowed("All")
    }
    fn accepts(&self, _: &usize, _: &&'static str) -> bool {
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Widget {
    Reorder,
    TreeReorder,
    Transfer,
    Area,
    Lasso,
    Move,
    Resize,
    Spans,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Scroller {
    /// The app wraps the widget in the scroll area.
    Around,
    /// The app makes the element the widget gives it the scroll area.
    Itself,
    /// The app makes each of a transfer's lists a scroll area.
    EachList,
    /// A list along a row, right to left, in a scroll area that scrolls across.
    Across,
    /// A board or an area the app draws at half its size in the scroll area.
    AroundZoomed,
}

impl Scroller {
    fn zoom(self) -> f32 {
        match self {
            Scroller::AroundZoomed => 0.5,
            _ => 1.0,
        }
    }
}

/// Every widget in every scroll area its doc allows.
pub(crate) const CASES: [(Widget, Scroller); 14] = [
    (Widget::Reorder, Scroller::Around),
    (Widget::Reorder, Scroller::Itself),
    (Widget::TreeReorder, Scroller::Around),
    (Widget::TreeReorder, Scroller::Itself),
    (Widget::Transfer, Scroller::Around),
    (Widget::Transfer, Scroller::Itself),
    (Widget::Transfer, Scroller::EachList),
    (Widget::Area, Scroller::Around),
    (Widget::Lasso, Scroller::Around),
    (Widget::Move, Scroller::Around),
    (Widget::Move, Scroller::Itself),
    (Widget::Resize, Scroller::Around),
    (Widget::Resize, Scroller::Itself),
    (Widget::Spans, Scroller::Around),
];

/// When the app turns on Rune's edge scrolling for pointer drags.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Edges {
    Never,
    WhileDragging,
    Always,
}

pub(crate) struct App {
    widget: Widget,
    scroller: Scroller,
    edges: Edges,
    things: Vec<Thing>,
    lists: OneList,
    reorder: ReorderState<usize>,
    tree: TreeReorderState<usize>,
    transfer: TransferState<&'static str, usize>,
    value: Point,
    area: AreaState,
    selected: Vec<usize>,
    lasso: LassoState<usize>,
    moving: ui_behaviors::Move<usize>,
    resize: ResizeState<usize>,
    spans: ui_behaviors::Spans<usize, &'static str>,
    drops: usize,
    /// The board lays out right to left, this much wider than the area.
    rtl_wider: Option<f32>,
}

fn things(inset: f64) -> Vec<Thing> {
    (0..ROWS)
        .map(|id| Thing {
            id,
            name: format!("Thing {id}"),
            at: Rect::new(inset, id as f64 * f64::from(ROW), 70.0, f64::from(ROW)),
        })
        .collect()
}

fn line(handle: El) -> El {
    row().size(WIDTH, ROW).center_y().child(handle)
}

fn scrolls(s: &App, area: El) -> El {
    let on = match s.edges {
        Edges::Never => false,
        Edges::WhileDragging => dragging(s),
        Edges::Always => true,
    };
    let area = area.size(WIDTH, BOTTOM - TOP);
    let area = match s.scroller {
        Scroller::Across => area.scroll_x().dir(Direction::Rtl),
        _ => area.scroll(ScrollSpec::default()),
    };
    area.scroll_drag_auto_scroll(DragAutoScroll::default().on_pointer_drag(on))
}

fn dragging(s: &App) -> bool {
    match s.widget {
        Widget::Reorder => (s.reorder.model().moving(&s.things)).is_some_and(|m| m.pointer),
        Widget::TreeReorder => (s.tree.model().moving(&s.things)).is_some_and(|m| m.pointer),
        Widget::Transfer => (s.transfer.model().moving(&s.lists)).is_some_and(|m| m.pointer),
        Widget::Area => s.area.model().drag_id().is_some(),
        Widget::Lasso => s.lasso.model().draft().is_some(),
        Widget::Move => s.moving.draft().is_some(),
        Widget::Resize => s.resize.model().draft().is_some(),
        Widget::Spans => s.spans.draft(&s.things).is_some(),
    }
}

fn widget(s: &App, cx: &mut Cx<App>) -> El {
    let ltr = LayoutDirection::LeftToRight;
    let dir = match s.scroller {
        Scroller::Across => LayoutDirection::RightToLeft,
        _ => ltr,
    };
    match s.widget {
        Widget::Reorder => Reorder::new("w", lens!(App => things, reorder))
            .item(|s: &App, _, handle| match s.scroller {
                Scroller::Across => line(handle).size(ROW, ROW),
                _ => line(handle),
            })
            .on_reorder(|s: &mut App, order, _, _: &mut Tx| {
                s.drops += 1;
                s.things
                    .sort_by_key(|t| order.iter().position(|k| *k == t.id));
                true
            })
            .view(s, cx, "Things", dir),
        Widget::TreeReorder => TreeReorder::new("w", lens!(App => things, tree))
            .row(|_, _, handle| line(handle))
            .on_move(|s: &mut App, commit, _: &mut Tx| {
                s.drops += 1;
                s.things
                    .sort_by_key(|t| commit.rows.iter().position(|r| r.key == t.id));
                true
            })
            .view(s, cx, "Things", ltr),
        Widget::Transfer => Transfer::new("w", lens!(App => lists, transfer))
            .item(|_, _, handle| line(handle))
            .list(|s: &App, _, list| match s.scroller {
                Scroller::EachList => scrolls(s, list),
                _ => list.size(WIDTH, CONTENT),
            })
            .on_transfer(|s: &mut App, change, _: &mut Tx| {
                s.drops += 1;
                let order = &change.lists[0].1;
                s.lists
                    .0
                    .sort_by_key(|t| order.iter().position(|k| *k == t.id));
                true
            })
            .view(s, cx, ltr),
        Widget::Area => Area::new("w", lens!(App => area), |s: &App| s.value)
            .on_change(|s: &mut App, change, _: &mut Tx| {
                s.value = change.value;
                true
            })
            .on_commit(|s: &mut App, _, _: &mut Tx| s.drops += 1)
            .view(s, cx, "Pad", ltr, el().size(WIDTH, CONTENT)),
        Widget::Lasso => Lasso::new("w", lens!(App => things, lasso))
            .item(|s: &App, item| {
                let at = s.things[*item.key].at;
                let look = el()
                    .role("checkbox")
                    .label(item.label.to_string())
                    .absolute(at.x as f32, at.y as f32)
                    .size(at.w as f32, at.h as f32);
                match item.touched {
                    true => look.description("touched"),
                    false => look,
                }
            })
            .on_select(|s: &mut App, keys, _: &mut Tx| {
                s.drops += 1;
                s.selected = keys;
                true
            })
            .view(s, cx, "Things")
            .size(WIDTH, CONTENT),
        Widget::Move => Move::new("w", lens!(App => things, moving))
            .item(|s: &App, item| {
                let at = s.things[*item.key].at;
                el().size(at.w as f32, at.h as f32)
            })
            .on_move(|s: &mut App, moved, _, _: &mut Tx| {
                s.drops += 1;
                for (key, to) in moved {
                    (s.things[key].at.x, s.things[key].at.y) = (to.x, to.y);
                }
                true
            })
            .scale(|s: &App| s.scroller.zoom().into())
            .view(s, cx, "Things")
            .size(WIDTH, CONTENT),
        Widget::Resize => Resize::new("w", lens!(App => things, resize))
            .handles(&[Handle::East, Handle::South])
            .on_resize(|s: &mut App, key, rect, _, _: &mut Tx| {
                s.drops += 1;
                s.things[key].at = rect;
                true
            })
            .scale(|s: &App| s.scroller.zoom().into())
            .view(s, cx, "Things")
            .size(WIDTH, CONTENT),
        Widget::Spans => col().children(
            Spans::new("w", lens!(App => things, spans), |_| vec!["Day"])
                .on_change(|s: &mut App, change, _: &mut Tx| {
                    s.drops += 1;
                    let at = &mut s.things[change.key].at;
                    (at.y, at.h) = (change.span.start, change.span.end - change.span.start);
                    true
                })
                .view(s, cx, ltr)
                .into_iter()
                .map(|(_, track)| track.size(WIDTH, CONTENT)),
        ),
    }
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let widget = match s.rtl_wider {
        Some(wider) => (widget(s, cx).dir(Direction::Rtl)).size(WIDTH + wider, CONTENT),
        None => widget(s, cx),
    };
    let area = match s.scroller {
        Scroller::Around => scrolls(s, col().key("area").child(widget)),
        Scroller::AroundZoomed => {
            let zoomed = widget.scale(s.scroller.zoom()).origin(0.0, 0.0);
            scrolls(s, col().key("area").child(zoomed))
        }
        Scroller::Across => scrolls(s, row().key("area").child(widget)),
        Scroller::Itself => scrolls(s, widget),
        Scroller::EachList => widget,
    };
    col()
        .size(WIDTH, 400.0)
        .child(el().key("header").size(WIDTH, TOP))
        .child(area)
}

pub(crate) fn run(widget: Widget, scroller: Scroller, edges: Edges) -> Runtime<App> {
    let layout = match scroller {
        Scroller::Across => Layout::Horizontal,
        _ => Layout::Vertical,
    };
    let unit = Grid::new(0.0, 1.0, 0.0001).unwrap();
    let app = App {
        widget,
        scroller,
        edges,
        things: things(20.0),
        lists: OneList(things(0.0)),
        reorder: ReorderState::new(ui_behaviors::Reorder::new(layout)),
        tree: TreeReorderState::new(ui_behaviors::TreeReorder::new()),
        transfer: TransferState::default(),
        value: Point::new(0.5, 0.5),
        area: AreaState::new(ui_behaviors::Area::new(unit.clone(), unit)),
        selected: Vec::new(),
        lasso: LassoState::new(ui_behaviors::Lasso::new()),
        moving: ui_behaviors::Move::new(moving::Options::default()),
        resize: ResizeState::new(ui_behaviors::Resize::new(resize::Options::default())),
        spans: ui_behaviors::Spans::new(spans::Options {
            min: 0.0,
            max: f64::from(CONTENT),
            step: 1.0,
            axis: Axis::Y,
            ..spans::Options::default()
        }),
        drops: 0,
        rtl_wider: None,
    };
    let mut rt = Runtime::new(app, view, (WIDTH, 400.0), Env::default());
    frames(&mut rt, 3);
    rt
}

fn frames(rt: &mut Runtime<App>, count: usize) {
    for _ in 0..count {
        rt.frame(FRAME);
    }
}

/// How far the area has scrolled, read off the content's top or an item no drag here moves.
fn scrolled(rt: &Runtime<App>) -> f32 {
    let top = match rt.state.widget {
        Widget::Spans => rect(rt, "w/track/Day")[1],
        Widget::Area | Widget::Lasso => rect(rt, "w")[1],
        _ => rect(rt, "w/row/0")[1],
    };
    TOP - top
}

/// Where a press starts the widget's drag: on Thing 1, or on the surface at the same height.
fn grip(rt: &Runtime<App>) -> (f32, f32) {
    match rt.state.widget {
        Widget::Reorder | Widget::TreeReorder | Widget::Transfer => center(rt, "w/handle/1"),
        Widget::Area | Widget::Lasso => (150.0, rect(rt, "w")[1] + 60.0),
        Widget::Move | Widget::Spans => center(rt, "w/row/1"),
        Widget::Resize => center(rt, "w/row/1/s"),
    }
}

/// Presses the widget and gives where the pointer goes on from: the same place, or for a lasso
/// the things' middle, so its rectangle is as wide as it takes to touch them.
fn press(rt: &mut Runtime<App>) -> (f32, f32) {
    let (x, y) = grip(rt);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    frames(rt, 2);
    match rt.state.widget {
        Widget::Lasso => (70.0, y),
        _ => (x, y),
    }
}

fn drag_to(rt: &mut Runtime<App>, (x, from): (f32, f32), to: f32) {
    for step in 1..=4 {
        rt.pointer_move(x, from + (to - from) * step as f32 / 4.0);
        rt.frame(FRAME);
    }
}

/// How far what the widget draws under the pointer is from the pointer held at `y`: the copy of
/// the item dragged, the thumb, the item, the edge resized, the rectangle's corner or the span.
fn gap(rt: &Runtime<App>, y: f32) -> f32 {
    let middle = |key: &str| center(rt, key).1;
    let bottom = |[_, y, _, h]: [f32; 4]| y + h;
    let at = match rt.state.widget {
        Widget::Reorder | Widget::TreeReorder | Widget::Transfer => middle("w/preview"),
        Widget::Area => middle("w/thumb"),
        Widget::Lasso => bottom(rect(rt, "w/lasso")),
        Widget::Resize => bottom(rect(rt, "w/row/1")),
        Widget::Move | Widget::Spans => middle("w/row/1"),
    };
    at - y
}

/// Where the release left what the drag changed: the middle of the item, the thumb or the span,
/// the edge resized, or the end of the last item the rectangle selected.
fn landed(rt: &Runtime<App>) -> f32 {
    match rt.state.widget {
        Widget::Area => center(rt, "w/thumb").1,
        Widget::Lasso => {
            let last = rt.state.selected.iter().max().expect("a selection");
            let [_, y, _, h] = rect(rt, &format!("w/row/{last}"));
            y + h
        }
        Widget::Resize => {
            let [_, y, _, h] = rect(rt, "w/row/1");
            y + h
        }
        _ => center(rt, "w/row/1").1,
    }
}

fn key(rt: &mut Runtime<App>, key: Key) {
    let mods = Mods::default();
    rt.key(KeyEvent { key, mods });
}

fn escape(rt: &mut Runtime<App>) {
    key(rt, Key::Escape);
}

#[test]
fn a_drag_held_near_the_edge_scrolls_and_drops_where_the_pointer_is() {
    for (widget, scroller) in CASES {
        for edges in [Edges::WhileDragging, Edges::Always] {
            let case = format!("{widget:?}, {scroller:?}, {edges:?}");
            let mut rt = run(widget, scroller, edges);
            let (x, y) = press(&mut rt);
            drag_to(&mut rt, (x, y), NEAR_BOTTOM);
            frames(&mut rt, 20);
            let held = scrolled(&rt);
            assert!(held > 100.0, "{case}: a still pointer scrolled {held}");
            assert!(held < FURTHEST, "{case}: short of the end, at {held}");
            let trails = gap(&rt, NEAR_BOTTOM);
            assert!(
                trails.abs() <= A_FRAME_OF_SCROLLING,
                "{case}: it follows the content while it scrolls, {trails} from the pointer"
            );
            rt.pointer_move(x, MIDDLE);
            frames(&mut rt, 3);
            let stopped = scrolled(&rt);
            let off = gap(&rt, MIDDLE);
            assert!(off.abs() <= 0.5, "{case}: {off} from the pointer");
            frames(&mut rt, 10);
            assert_eq!(scrolled(&rt), stopped, "{case}: away from the edge");
            rt.pointer_up(x, MIDDLE);
            frames(&mut rt, 3);
            assert_eq!(rt.state.drops, 1, "{case}");
            let off = landed(&rt) - MIDDLE;
            let within = match widget {
                Widget::Area | Widget::Move | Widget::Resize | Widget::Spans => 0.5,
                _ => ROW,
            };
            assert!(off.abs() <= within, "{case}: landed {off} from the pointer");
        }
    }
}

#[test]
fn a_drag_held_at_the_edge_reaches_the_contents_end_and_no_further() {
    for (widget, scroller) in CASES {
        let case = format!("{widget:?}, {scroller:?}");
        let mut rt = run(widget, scroller, Edges::WhileDragging);
        let from = press(&mut rt);
        drag_to(&mut rt, from, NEAR_BOTTOM);
        frames(&mut rt, 300);
        assert_eq!(scrolled(&rt), FURTHEST, "{case}");
        let off = gap(&rt, NEAR_BOTTOM);
        let expected = match widget {
            Widget::Spans => -10.0, // its end is the track's end
            _ => 0.0,
        };
        assert!(
            (off - expected).abs() <= 0.5,
            "{case}: {off} from the pointer"
        );
    }
}

#[test]
fn a_drag_out_of_the_scroll_area_stops_scrolling_and_goes_on() {
    for (widget, scroller) in CASES {
        let case = format!("{widget:?}, {scroller:?}");
        let mut rt = run(widget, scroller, Edges::WhileDragging);
        let (x, y) = press(&mut rt);
        drag_to(&mut rt, (x, y), NEAR_BOTTOM);
        frames(&mut rt, 10);
        rt.pointer_move(x, BOTTOM + 20.0);
        frames(&mut rt, 2);
        let out = scrolled(&rt);
        let off = gap(&rt, BOTTOM + 20.0);
        assert!(off.abs() <= 0.5, "{case}: {off} from the pointer outside");
        frames(&mut rt, 20);
        assert_eq!(scrolled(&rt), out, "{case}: outside the area");
        rt.pointer_move(x, NEAR_BOTTOM);
        frames(&mut rt, 10);
        assert!(scrolled(&rt) > out, "{case}: back at the edge");
    }
}

#[test]
fn escape_stops_the_scroll_and_puts_the_drag_back() {
    for (widget, scroller) in CASES {
        let case = format!("{widget:?}, {scroller:?}");
        let mut rt = run(widget, scroller, Edges::WhileDragging);
        let from = press(&mut rt);
        drag_to(&mut rt, from, NEAR_BOTTOM);
        frames(&mut rt, 10);
        escape(&mut rt);
        frames(&mut rt, 2);
        let at = scrolled(&rt);
        assert!(at > 0.0, "{case}: the area stays where it scrolled to");
        frames(&mut rt, 20);
        assert_eq!(scrolled(&rt), at, "{case}");
        let commits = usize::from(widget == Widget::Area);
        assert_eq!(rt.state.drops, commits, "{case}: an area commits on Escape");
        assert!(!dragging(&rt.state), "{case}");
    }
}

#[test]
fn only_a_drag_the_app_turns_edge_scrolling_on_for_scrolls() {
    for (widget, scroller) in CASES {
        let mut rt = run(widget, scroller, Edges::Never);
        let from = press(&mut rt);
        drag_to(&mut rt, from, NEAR_BOTTOM);
        frames(&mut rt, 20);
        assert_eq!(scrolled(&rt), 0.0, "{widget:?}, {scroller:?}");
    }
}

/// Presses near the bottom edge and shakes the pointer a point.
fn shaky_press(rt: &mut Runtime<App>) -> (f32, f32) {
    let (x, y) = match rt.state.widget {
        Widget::Reorder | Widget::TreeReorder | Widget::Transfer => center(rt, "w/handle/4"),
        Widget::Area | Widget::Lasso => (150.0, NEAR_BOTTOM),
        Widget::Move | Widget::Spans => center(rt, "w/row/4"),
        Widget::Resize => {
            let (x, y) = center(rt, "w/row/4/s");
            (x, y - 4.0)
        }
    };
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(FRAME);
    rt.pointer_move(x, y + 1.0);
    frames(rt, 10);
    (x, y + 1.0)
}

#[test]
fn a_click_near_the_edge_scrolls_nothing_while_only_a_drag_turns_it_on() {
    for (widget, scroller) in CASES {
        if widget == Widget::Area {
            continue; // an area drags from the press on
        }
        let mut rt = run(widget, scroller, Edges::WhileDragging);
        let (x, y) = shaky_press(&mut rt);
        assert_eq!(scrolled(&rt), 0.0, "{widget:?}, {scroller:?}");
        rt.pointer_up(x, y);
        frames(&mut rt, 3);
        assert_eq!(rt.state.drops, 0, "{widget:?}, {scroller:?}");
    }
}

#[test]
fn content_that_scrolls_under_a_held_press_picks_no_item_or_box_up() {
    for widget in [Widget::Move, Widget::Resize] {
        for scroller in [Scroller::Around, Scroller::Itself] {
            let case = format!("{widget:?}, {scroller:?}");
            let mut rt = run(widget, scroller, Edges::Always);
            let (x, y) = shaky_press(&mut rt);
            assert!(scrolled(&rt) > 20.0, "{case}: scrolled {}", scrolled(&rt));
            assert!(!dragging(&rt.state), "{case}");
            rt.pointer_up(x, y);
            frames(&mut rt, 3);
            assert_eq!(rt.state.drops, 0, "{case}");
        }
    }
}

#[test]
fn a_board_drawn_at_half_its_size_keeps_the_drag_under_the_pointer() {
    for widget in [Widget::Move, Widget::Resize] {
        let mut rt = run(widget, Scroller::AroundZoomed, Edges::WhileDragging);
        let (x, y) = press(&mut rt);
        drag_to(&mut rt, (x, y), NEAR_BOTTOM);
        frames(&mut rt, 20);
        assert!(scrolled(&rt) > 100.0, "{widget:?}");
        rt.pointer_move(x, MIDDLE);
        frames(&mut rt, 3);
        let off = gap(&rt, MIDDLE);
        assert!(off.abs() <= 0.5, "{widget:?}: {off} from the pointer");
        rt.pointer_up(x, MIDDLE);
        frames(&mut rt, 3);
        let off = landed(&rt) - MIDDLE;
        assert!(off.abs() <= 0.5, "{widget:?}: landed {off} away");
    }
}

#[test]
fn a_drag_picked_up_near_the_edge_scrolls_from_the_pointers_next_move() {
    let mut rt = run(Widget::Reorder, Scroller::Around, Edges::WhileDragging);
    let (x, y) = shaky_press(&mut rt);
    rt.pointer_move(x, y + 4.0);
    frames(&mut rt, 10);
    assert!(dragging(&rt.state));
    assert_eq!(scrolled(&rt), 0.0, "the view turned it on after that move");
    rt.pointer_move(x, y + 5.0);
    frames(&mut rt, 10);
    assert!(scrolled(&rt) > 20.0, "scrolled {}", scrolled(&rt));
}

#[test]
fn a_touch_held_near_the_edge_scrolls_and_drops_there() {
    let mut rt = run(Widget::Reorder, Scroller::Around, Edges::WhileDragging);
    let (x, y) = center(&rt, "w/handle/1");
    rt.touch(1, TouchPhase::Started, x, y, 0.01);
    frames(&mut rt, 2);
    for (y, at) in [(MIDDLE, 0.04), (NEAR_BOTTOM, 0.07)] {
        rt.touch(1, TouchPhase::Moved, x, y, at);
        frames(&mut rt, 2);
    }
    frames(&mut rt, 20);
    assert!(scrolled(&rt) > 100.0, "scrolled {}", scrolled(&rt));
    rt.touch(1, TouchPhase::Ended, x, NEAR_BOTTOM, 0.45);
    frames(&mut rt, 3);
    assert_eq!(rt.state.drops, 1);
    assert!((landed(&rt) - NEAR_BOTTOM).abs() <= ROW);
}

#[test]
fn a_right_to_left_board_that_widens_keeps_the_drag_under_the_pointer() {
    for (widget, grip) in [(Widget::Move, "w/row/1"), (Widget::Resize, "w/row/1/e")] {
        let mut rt = run(widget, Scroller::Around, Edges::Never);
        let widen = |rt: &mut Runtime<App>, by: f32| {
            rt.update(|s, tx| {
                s.rtl_wider = Some(by);
                tx.instant();
            });
            frames(rt, 3);
        };
        widen(&mut rt, 0.0);
        let (x, y) = center(&rt, grip);
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        frames(&mut rt, 2);
        rt.pointer_move(x + 12.0, y);
        frames(&mut rt, 3);
        widen(&mut rt, 40.0);
        assert_eq!(rect(&rt, "w")[..3], [0.0, TOP, WIDTH + 40.0], "{widget:?}");
        rt.pointer_move(x + 20.0, y);
        frames(&mut rt, 3);
        assert_eq!(center(&rt, grip), (x + 20.0, y), "{widget:?}");
        rt.pointer_up(x + 20.0, y);
        frames(&mut rt, 3);
        assert_eq!(center(&rt, grip), (x + 20.0, y), "{widget:?}, dropped");
    }
}

fn in_view(rt: &Runtime<App>, key: &str) -> bool {
    let [x, y, w, h] = rect(rt, key);
    x >= -0.5 && x + w <= WIDTH + 0.5 && y >= TOP - 0.5 && y + h <= BOTTOM + 0.5
}

#[test]
fn a_key_that_moves_an_item_scrolls_it_into_view_and_so_does_escape() {
    let lists = [Widget::Reorder, Widget::TreeReorder, Widget::Transfer];
    let across = (Widget::Reorder, Scroller::Across);
    let cases = (CASES.into_iter().filter(|(w, _)| lists.contains(w))).chain([across]);
    for (widget, scroller) in cases {
        let case = format!("{widget:?}, {scroller:?}");
        let mut rt = run(widget, scroller, Edges::WhileDragging);
        let pick_up = |rt: &mut Runtime<App>| {
            rt.update(|_, tx| tx.focus("w/handle/1", true));
            frames(rt, 2);
            key(rt, Key::Text(" ".into()));
            frames(rt, 2);
        };
        pick_up(&mut rt);
        assert!(in_view(&rt, "w/row/0"), "{case}: a pickup scrolls nothing");
        let forward = match scroller {
            Scroller::Across => Key::Left,
            _ => Key::Down,
        };
        for step in 0..8 {
            key(&mut rt, forward.clone());
            frames(&mut rt, 2);
            assert!(in_view(&rt, "w/row/1"), "{case}: step {step}");
        }
        key(&mut rt, Key::End);
        frames(&mut rt, 2);
        assert!(in_view(&rt, "w/row/1"), "{case}: End");
        assert!(!in_view(&rt, "w/row/0"), "{case}: End");
        escape(&mut rt);
        frames(&mut rt, 2);
        assert!(in_view(&rt, "w/row/1"), "{case}: Escape");
        assert!(!in_view(&rt, "w/row/19"), "{case}: Escape");
        assert_eq!(rt.state.drops, 0, "{case}");

        pick_up(&mut rt);
        key(&mut rt, Key::End);
        key(&mut rt, Key::Text(" ".into()));
        frames(&mut rt, 2);
        assert_eq!(rt.state.drops, 1, "{case}");
        assert!(in_view(&rt, "w/row/1"), "{case}: dropped at the end");
    }
}

/// The last place in view is cut off here, so a drag over it would scroll if it revealed its item.
#[test]
fn a_pointer_drag_scrolls_no_item_into_view() {
    for widget in [Widget::Reorder, Widget::TreeReorder, Widget::Transfer] {
        let mut rt = run(widget, Scroller::Around, Edges::Never);
        rt.update(|_, tx| tx.scroll_to_instant("area", 0.0, 38.0));
        frames(&mut rt, 3);
        let before = scrolled(&rt);
        let from = press(&mut rt);
        drag_to(&mut rt, from, BOTTOM - 5.0);
        frames(&mut rt, 3);
        assert!(dragging(&rt.state), "{widget:?}");
        assert!(!in_view(&rt, "w/row/1"), "{widget:?}");
        escape(&mut rt);
        frames(&mut rt, 3);
        assert_eq!((before, scrolled(&rt)), (38.0, 38.0), "{widget:?}");
    }
}
