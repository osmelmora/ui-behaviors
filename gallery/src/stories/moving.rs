use rune::{Cx, El, LiveRegion, Tx, el, row, text};
use rune_ui_behaviors::testing::{ExpectedMoveItem, MovePattern, Pattern};
use rune_ui_behaviors::{Move, MoveItemView, lens};
use ui_behaviors::moving::{Bounds, Options, Piece};
use ui_behaviors::{Item, Point};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

#[derive(Clone, Copy)]
pub struct Card {
    name: &'static str,
    at: Point,
    pinned: bool,
    bounds: Bounds,
}

struct Layout {
    items: &'static [(&'static str, f64, f64, bool)],
    selected: &'static [&'static str],
    size: (f64, f64),
    board: (f64, f64),
    step: f64,
    zoom: f64,
}

pub struct MoveStory {
    items: Vec<Card>,
    moving: ui_behaviors::Move<&'static str>,
    layout: &'static Layout,
    zoomed: bool,
    refuse: bool,
    slot: Slot,
}

staged!(MoveStory);

impl Item for Card {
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

impl Piece for Card {
    fn position(&self) -> Point {
        self.at
    }
    fn bounds(&self) -> Option<Bounds> {
        Some(self.bounds)
    }
}

const NAME: &str = "Board";

const STICKERS: Layout = Layout {
    items: &[
        ("Cactus", 24.0, 28.0, false),
        ("Lemon", 108.0, 96.0, false),
        ("Rocket", 192.0, 20.0, false),
        ("Star", 60.0, 100.0, true),
    ],
    selected: &["Lemon", "Rocket", "Star"],
    size: (40.0, 40.0),
    board: (256.0, 160.0),
    step: 4.0,
    zoom: 0.5,
};

const NOTES: Layout = Layout {
    items: &[
        ("Idea", 100.0, 140.0, false),
        ("Plan", 20.0, 20.0, false),
        ("Draft", 100.0, 60.0, false),
        ("Ship", 180.0, 120.0, true),
    ],
    selected: &["Plan", "Draft", "Ship"],
    size: (64.0, 32.0),
    board: (244.0, 172.0),
    step: 20.0,
    zoom: 1.5,
};

impl Layout {
    fn bounds(&self) -> Bounds {
        Bounds {
            min_x: 0.0,
            min_y: 0.0,
            max_x: self.board.0 - self.size.0,
            max_y: self.board.1 - self.size.1,
        }
    }
}

fn build(layout: &'static Layout) -> MoveStory {
    MoveStory {
        items: (layout.items.iter())
            .map(|&(name, x, y, pinned)| Card {
                name,
                at: Point::new(x, y),
                pinned,
                bounds: layout.bounds(),
            })
            .collect(),
        moving: ui_behaviors::Move::new(Options {
            step: layout.step,
            large_step: None,
        }),
        layout,
        zoomed: false,
        refuse: false,
        slot: Slot::default(),
    }
}

fn init() -> MoveStory {
    build(&STICKERS)
}

fn piece(p: Pal, layout: &Layout, item: &MoveItemView<'_, &'static str>) -> El {
    let selected = layout.selected.contains(item.key);
    let fill = match (item.disabled, selected) {
        (true, _) => p.sunken,
        (false, true) => p.accent_soft,
        (false, false) => p.surface,
    };
    let ink = if item.disabled { p.faint } else { p.text };
    let card = row()
        .size(layout.size.0 as f32, layout.size.1 as f32)
        .center()
        .radius(look::RADIUS)
        .fill(fill)
        .outline(1.0, 0.0, if selected { p.accent } else { p.line })
        .focus_ring(2.0, 2.0, p.accent)
        .child(
            text(item.label.to_string())
                .font(look::SMALL_STRONG)
                .color(ink),
        );
    match item.dragging {
        true => card.shadow(4.0, 12.0, p.scrim).opacity(0.9),
        false => card,
    }
}

fn board(s: &MoveStory, p: Pal) -> Move<MoveStory, Vec<Card>> {
    let layout = s.layout;
    Move::new("board", lens!(MoveStory => items, moving))
        .item(move |_, item| piece(p, layout, item))
        .group(|s: &MoveStory, key| match s.layout.selected.contains(key) {
            true => s.layout.selected.to_vec(),
            false => vec![*key],
        })
        .scale(zoom)
        .on_move(|s: &mut MoveStory, moved, _, _: &mut Tx| {
            if s.refuse {
                return false;
            }
            for (key, to) in moved {
                if let Some(item) = s.items.iter_mut().find(|i| i.name == key) {
                    item.at = to;
                }
            }
            true
        })
}

fn zoom(s: &MoveStory) -> f64 {
    match s.zoomed {
        true => s.layout.zoom,
        false => 1.0,
    }
}

fn view(s: &MoveStory, cx: &mut Cx<MoveStory>) -> El {
    let p = look::pal(cx);
    let (w, h) = s.layout.board;
    let surface = board(s, p)
        .view(s, cx, NAME)
        .size(w as f32, h as f32)
        .radius(look::RADIUS)
        .fill(p.sunken)
        .outline(1.0, 0.0, p.line)
        .scale(zoom(s) as f32)
        .origin(0.0, 0.0);
    let held: Vec<String> = (s.items.iter())
        .map(|i| format!("{} {}, {}", i.name, i.at.x, i.at.y))
        .collect();
    let held = held.join("; ");
    let refuse = match s.refuse {
        true => "Take moves",
        false => "Refuse moves",
    };
    let refuse = look::button(p, refuse)
        .key("refuse")
        .role("button")
        .label(refuse)
        .on_press(|s: &mut MoveStory| s.refuse = !s.refuse);
    let zoom_words = match s.zoomed {
        true => "Zoom 100%".to_owned(),
        false => format!("Zoom {}%", s.layout.zoom * 100.0),
    };
    let zoom = look::button(p, &zoom_words)
        .key("zoom")
        .role("button")
        .label(zoom_words.clone())
        .on_press(|s: &mut MoveStory| s.zoomed = !s.zoomed);
    let note = format!(
        "Drag an item, or focus it and press Alt with an arrow to move it {} points. Add Shift \
         to move ten times as far. Escape during a drag puts it back. The selected items move \
         together, and {} is pinned.",
        s.layout.step,
        s.items.iter().find(|i| i.pinned).map_or("", |i| i.name),
    );
    look::page(p, "Move", &note)
        .child(row().child(look::stop::<MoveStory>(p, "before", "Before")))
        .child(row().h((h * s.layout.zoom.max(1.0)) as f32).child(surface))
        .child(row().child(look::stop::<MoveStory>(p, "after", "After")))
        .child(row().gap(8.0).child(refuse).child(zoom))
        .child(
            look::readouts().child(
                row()
                    .gap(4.0)
                    .center_y()
                    .child(text("Positions").font(look::SMALL).color(p.muted))
                    .child(
                        el().key("positions")
                            .role("status")
                            .live_region(LiveRegion::Off)
                            .label(held.clone())
                            .child(text(held).font(look::SMALL_STRONG).color(p.text)),
                    ),
            ),
        )
}

fn pattern(s: &MoveStory) -> Pattern {
    let layout = s.layout;
    let bounds = layout.bounds();
    Pattern::Move(Box::new(MovePattern {
        board_key: "board".into(),
        name: NAME.into(),
        before_key: "before".into(),
        after_key: "after".into(),
        items: (s.items.iter())
            .map(|i| ExpectedMoveItem {
                key: format!("board/row/{}", i.name),
                name: i.name.into(),
                position: (i.at.x, i.at.y),
                size: layout.size,
                enabled: !i.pinned,
            })
            .collect(),
        step: layout.step,
        large_step: layout.step * 10.0,
        bounds: [bounds.min_x, bounds.min_y, bounds.max_x, bounds.max_y],
        group: layout.selected.iter().map(|&k| k.to_owned()).collect(),
        positions_key: "positions".into(),
        refuse_key: "refuse".into(),
        zoom_key: "zoom".into(),
        zoom: layout.zoom,
    }))
}

const STICKER_KEYS: &[Step] = &[
    Step::key(Press::Tab, "Tab onto Cactus"),
    Step::key(Press::Right, "Alt with Right moves it 4 points").alt(),
    Step::key(Press::Down, "Alt with Down moves it 4 points down").alt(),
    Step::key(Press::Right, "Alt with Shift moves it 40 points")
        .alt()
        .shift(),
    Step::key(Press::Tab, "Tab onto Lemon"),
    Step::key(Press::Up, "Alt with Up moves Lemon and Rocket together").alt(),
    Step::key(Press::Tab, "Tab onto Rocket"),
    Step::key(Press::Tab, "Tab onto the pinned Star"),
    Step::key(Press::Down, "Alt with Down moves nothing").alt(),
];

const NOTE_KEYS: &[Step] = &[
    Step::key(Press::Tab, "Tab onto Idea"),
    Step::key(Press::Up, "Alt with Up moves it 20 points").alt(),
    Step::key(Press::Tab, "Tab onto Plan"),
    Step::key(Press::Down, "Alt with Down moves Plan and Draft together").alt(),
    Step::key(
        Press::Right,
        "Alt with Shift and Right stops them at the edge",
    )
    .alt()
    .shift(),
];

pub static DEF: Def<MoveStory> = Def {
    path: "Direct manipulation/Move",
    init,
    view,
    poll: None,
    size: (1100.0, 680.0),
    widget: "board",
    variants: &[
        Variant {
            name: "Stickers",
            apply: |_| {},
            start: "before",
            script: STICKER_KEYS,
            pattern: Some(pattern),
        },
        Variant {
            name: "Notes on a grid",
            apply: |s| *s = build(&NOTES),
            start: "before",
            script: NOTE_KEYS,
            pattern: Some(pattern),
        },
    ],
};
