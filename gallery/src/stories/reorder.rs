use rune::{Cx, Direction, DragAutoScroll, El, ScrollSpec, Tx, col, el, row, text};
use rune_ui_behaviors::testing::{
    EdgeScrollPattern, ExpectedOrientation, ExpectedReorderItem, Pattern, ReorderPattern,
};
use rune_ui_behaviors::{Reorder, ReorderItemView, ReorderState, lens};
use ui_behaviors::reorder::Layout;
use ui_behaviors::{Item, LayoutDirection};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

#[derive(Clone, Copy)]
pub struct Track {
    name: &'static str,
    pinned: bool,
}

impl Item for Track {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.name
    }
    fn label(&self) -> &str {
        self.name
    }
    fn disabled(&self) -> bool {
        self.pinned
    }
}

pub struct ReorderStory {
    tracks: Vec<Track>,
    state: ReorderState<&'static str>,
    dir: LayoutDirection,
    refuse: bool,
    /// The list scrolls in an area shorter than it.
    scrolls: bool,
    slot: Slot,
}

staged!(ReorderStory);

const NAME: &str = "Playlist";

const TRACKS: [Track; 5] = [
    Track {
        name: "Intro",
        pinned: false,
    },
    Track {
        name: "Ember",
        pinned: false,
    },
    Track {
        name: "Tides",
        pinned: true,
    },
    Track {
        name: "Lanterns",
        pinned: false,
    },
    Track {
        name: "Coda",
        pinned: false,
    },
];

const LONG: [&str; 20] = [
    "Intro",
    "Ember",
    "Tides",
    "Lanterns",
    "Harbor",
    "Foxglove",
    "Paper Moon",
    "Northbound",
    "Static",
    "Juniper",
    "Low Sun",
    "Marble",
    "Undertow",
    "Sparrow",
    "Glasshouse",
    "Driftwood",
    "Copper",
    "Evening Bell",
    "Homeward",
    "Coda",
];

fn init() -> ReorderStory {
    ReorderStory {
        tracks: TRACKS.into(),
        state: ReorderState::new(ui_behaviors::Reorder::new(Layout::Vertical)),
        dir: LayoutDirection::LeftToRight,
        refuse: false,
        scrolls: false,
        slot: Slot::default(),
    }
}

fn grip(p: Pal) -> El {
    let bar = || el().w(10.0).h(2.0).radius(1.0).fill(p.muted);
    col()
        .size(22.0, 22.0)
        .gap(2.0)
        .center()
        .radius(look::RADIUS - 2.0)
        .hover(p.hover)
        .press(p.press)
        .focus_ring(2.0, 0.0, p.accent)
        .children([bar(), bar(), bar()])
}

fn look(p: Pal, item: &ReorderItemView<'_, &'static str>, handle: El) -> El {
    let ink = if item.disabled { p.faint } else { p.text };
    let fill = match (item.preview, item.moving) {
        (true, _) => p.surface,
        (false, true) => p.accent_soft,
        (false, false) => p.surface,
    };
    let card = row()
        .w(180.0)
        .h(look::CONTROL + 6.0)
        .px(6.0)
        .gap(8.0)
        .center_y()
        .radius(look::RADIUS)
        .fill(fill)
        .outline(1.0, 0.0, if item.preview { p.accent } else { p.line })
        .child(handle)
        .child(text(item.label.to_string()).font(look::BODY).color(ink));
    match (item.dragging, item.disabled) {
        (true, _) => card.opacity(0.5),
        (false, true) => card.child(text("Pinned").font(look::SMALL).color(p.muted)),
        (false, false) => card,
    }
}

fn playlist(p: Pal) -> Reorder<ReorderStory, Vec<Track>> {
    Reorder::new("playlist", lens!(ReorderStory => tracks, state))
        .item(move |_, item, handle| look(p, item, handle))
        .handle(move |_, _| grip(p))
        .on_reorder(|s: &mut ReorderStory, order, _, _: &mut Tx| {
            if s.refuse {
                return false;
            }
            s.tracks
                .sort_by_key(|t| order.iter().position(|k| *k == t.name));
            true
        })
}

/// A drag near the area's edge scrolls it. A press that doesn't drag yet scrolls nothing.
fn scroll_area(s: &ReorderStory, p: Pal, list: El) -> El {
    let dragging = (s.state.model().moving(&s.tracks)).is_some_and(|m| m.pointer);
    col()
        .key("area")
        .size(200.0, 200.0)
        .radius(look::RADIUS)
        .outline(1.0, 0.0, p.line)
        .scroll(ScrollSpec::default())
        .scroll_drag_auto_scroll(DragAutoScroll::default().on_pointer_drag(dragging))
        .child(list.padding(6.0))
}

fn view(s: &ReorderStory, cx: &mut Cx<ReorderStory>) -> El {
    let p = look::pal(cx);
    let list = playlist(p).view(s, cx, NAME, s.dir).gap(4.0);
    let list = match s.scrolls {
        true => scroll_area(s, p, list),
        false => list,
    };
    let dir = match s.dir {
        LayoutDirection::LeftToRight => Direction::Ltr,
        LayoutDirection::RightToLeft => Direction::Rtl,
    };
    let order: Vec<&str> = s.tracks.iter().map(|t| t.name).collect();
    let order = order.join(", ");
    let refuse = match s.refuse {
        true => "Take drops",
        false => "Refuse drops",
    };
    let refuse = look::button(p, refuse)
        .key("refuse")
        .role("button")
        .label(refuse)
        .on_press(|s: &mut ReorderStory| s.refuse = !s.refuse);
    let pointer = match s.scrolls {
        true => "Drag a handle near the list's edge and hold it there to scroll.",
        false => "Drag a handle to move a track. Tides is pinned.",
    };
    look::page(
        p,
        "Reorder",
        &format!(
            "Each track's handle picks it up with Space or Enter. The arrows, Home and End move \
             it, Space or Enter drops it, and Escape puts it back. {pointer}"
        ),
    )
    .dir(dir)
    .child(row().child(look::stop::<ReorderStory>(p, "before", "Before")))
    .child(row().child(list))
    .child(row().child(look::stop::<ReorderStory>(p, "after", "After")))
    .child(row().child(refuse))
    .children((!s.scrolls).then(|| {
        look::readouts().child(
            row()
                .gap(4.0)
                .center_y()
                .child(text("Order").font(look::SMALL).color(p.muted))
                .child(
                    el().key("order")
                        .role("status")
                        .label(order.clone())
                        .child(text(order).font(look::SMALL_STRONG).color(p.text)),
                ),
        )
    }))
}

fn pattern(s: &ReorderStory) -> Pattern {
    let layout = s.state.model().layout();
    Pattern::Reorder(Box::new(ReorderPattern {
        list_key: "playlist".into(),
        name: NAME.into(),
        before_key: "before".into(),
        after_key: "after".into(),
        items: TRACKS
            .iter()
            .map(|track| ExpectedReorderItem {
                key: format!("playlist/row/{}", track.name),
                name: track.name.into(),
                handle_key: format!("playlist/handle/{}", track.name),
                handle_name: format!("Reorder {}", track.name),
                enabled: !track.pinned,
            })
            .collect(),
        orientation: match layout {
            Layout::Horizontal => ExpectedOrientation::Horizontal,
            Layout::Vertical | Layout::Grid => ExpectedOrientation::Vertical,
        },
        rtl: s.dir == LayoutDirection::RightToLeft,
        order_key: "order".into(),
        refuse_key: "refuse".into(),
        preview_key: "playlist/preview".into(),
        whole_item: false,
    }))
}

fn edge_scroll(_: &ReorderStory) -> Pattern {
    Pattern::EdgeScroll(EdgeScrollPattern {
        area_key: "area".into(),
        press_key: "playlist/handle/Ember".into(),
        follows_key: "playlist/preview".into(),
        item_key: Some("playlist/row/Ember".into()),
        orientation: ExpectedOrientation::Vertical,
        rtl: false,
    })
}

const PLAYLIST: &[Step] = &[
    Step::key(Press::Tab, "Tab onto Intro's handle"),
    Step::key(Press::Tab, "Tab onto Ember's handle"),
    Step::key(Press::Space, "Space picks Ember up"),
    Step::key(Press::Down, "Down moves it past the pinned Tides"),
    Step::key(Press::Down, "Down again"),
    Step::key(Press::Space, "Space drops it fourth"),
    Step::key(Press::Space, "Space picks it up again"),
    Step::key(Press::Home, "Home moves it first"),
    Step::key(Press::Escape, "Escape puts it back"),
    Step::key(Press::Tab, "Tab moves on to Coda's handle"),
];

const RIGHT_TO_LEFT: &[Step] = &[
    Step::key(Press::Tab, "Tab onto Intro's handle"),
    Step::key(Press::Space, "Space picks Intro up"),
    Step::key(Press::Left, "Left moves it on, right to left"),
    Step::key(Press::Right, "Right moves it back"),
    Step::key(Press::End, "End moves it last"),
    Step::key(Press::Enter, "Enter drops it"),
];

const LONG_LIST: &[Step] = &[
    Step::key(Press::Tab, "Tab onto Intro's handle"),
    Step::key(Press::Space, "Space picks Intro up"),
    Step::key(Press::Down, "Down moves it past Ember"),
    Step::key(Press::Down, "Down again"),
    Step::key(Press::Space, "Space drops it third"),
];

pub static DEF: Def<ReorderStory> = Def {
    path: "Lists/Reorder",
    init,
    view,
    poll: None,
    size: (1100.0, 460.0),
    widget: "playlist",
    variants: &[
        Variant {
            name: "Playlist",
            apply: |_| {},
            start: "before",
            script: PLAYLIST,
            pattern: Some(pattern),
        },
        Variant {
            name: "Right to left",
            apply: |s| {
                s.dir = LayoutDirection::RightToLeft;
                s.state = ReorderState::new(ui_behaviors::Reorder::new(Layout::Horizontal));
            },
            start: "before",
            script: RIGHT_TO_LEFT,
            pattern: Some(pattern),
        },
        Variant {
            name: "Long list",
            apply: |s| {
                let track = |name| Track {
                    name,
                    pinned: false,
                };
                s.tracks = LONG.map(track).into();
                s.scrolls = true;
            },
            start: "before",
            script: LONG_LIST,
            pattern: Some(edge_scroll),
        },
    ],
};
