use rune::{Color, Cx, El, LiveRegion, Tx, col, el, row, text};
use rune_ui_behaviors::testing::{ExpectedLassoItem, LassoPattern, Pattern};
use rune_ui_behaviors::{Lasso, LassoItemView, LassoState, lens};
use ui_behaviors::Item;

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

#[derive(Clone, Copy)]
pub struct Piece {
    name: &'static str,
    rect: [f32; 4],
    radius: f32,
    locked: bool,
}

impl Item for Piece {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.name
    }
    fn label(&self) -> &str {
        self.name
    }
}

struct Layout {
    name: &'static str,
    items: &'static [Piece],
    canvas: (f32, f32),
}

const fn piece(name: &'static str, rect: [f32; 4], radius: f32, locked: bool) -> Piece {
    Piece {
        name,
        rect,
        radius,
        locked,
    }
}

const SHAPES: Layout = Layout {
    name: "Shapes",
    items: &[
        piece("Circle", [24.0, 24.0, 56.0, 56.0], 28.0, false),
        piece("Square", [134.0, 36.0, 56.0, 56.0], 4.0, false),
        piece("Dot", [70.0, 130.0, 56.0, 56.0], 28.0, false),
        piece("Tile", [206.0, 116.0, 56.0, 56.0], look::RADIUS, false),
        piece("Star", [250.0, 20.0, 40.0, 40.0], look::RADIUS, true),
    ],
    canvas: (320.0, 208.0),
};

const PHOTOS: Layout = Layout {
    name: "Photos",
    items: &[
        piece("Beach", [16.0, 16.0, 80.0, 60.0], look::RADIUS, false),
        piece("Forest", [112.0, 16.0, 80.0, 60.0], look::RADIUS, false),
        piece("City", [208.0, 16.0, 80.0, 60.0], look::RADIUS, true),
        piece("Lake", [16.0, 92.0, 80.0, 60.0], look::RADIUS, true),
        piece("Meadow", [112.0, 92.0, 80.0, 60.0], look::RADIUS, false),
        piece("Harbor", [208.0, 92.0, 80.0, 60.0], look::RADIUS, false),
    ],
    canvas: (304.0, 168.0),
};

const TOUCHED: &str = "In the rectangle";

pub struct LassoStory {
    items: Vec<Piece>,
    lasso: LassoState<&'static str>,
    selected: Vec<&'static str>,
    layout: &'static Layout,
    refuse: bool,
    slot: Slot,
}

staged!(LassoStory);

fn build(layout: &'static Layout) -> LassoStory {
    LassoStory {
        items: layout.items.to_vec(),
        lasso: LassoState::new(ui_behaviors::Lasso::new()),
        selected: Vec::new(),
        layout,
        refuse: false,
        slot: Slot::default(),
    }
}

fn init() -> LassoStory {
    build(&SHAPES)
}

fn toggle(s: &mut LassoStory, key: &'static str) {
    match s.selected.iter().position(|k| *k == key) {
        Some(at) => {
            s.selected.remove(at);
        }
        None => s.selected.push(key),
    }
}

fn swap(s: &mut LassoStory, tx: &mut Tx) {
    tx.instant();
    let last = s.items.len() - 1;
    let (first, end) = (s.items[0].rect, s.items[last].rect);
    s.items[0].rect = end;
    s.items[last].rect = first;
}

fn locked(s: &LassoStory, key: &str) -> bool {
    s.items.iter().any(|i| i.name == key && i.locked)
}

fn look_of(p: Pal, s: &LassoStory, item: &LassoItemView<'_, &'static str>) -> El {
    let key = *item.key;
    let Some(piece) = s.items.iter().find(|i| i.name == key) else {
        return el();
    };
    let [x, y, w, h] = piece.rect;
    let selected = s.selected.contains(&key);
    let fill = match (piece.locked, selected) {
        (true, _) => p.sunken,
        (false, true) => p.accent_soft,
        (false, false) => p.surface,
    };
    let edge = match (selected, item.touched) {
        (_, true) | (true, false) => p.accent,
        (false, false) => p.line,
    };
    let ink = if piece.locked { p.faint } else { p.text };
    let words = col().center().child(
        text(item.label.to_string())
            .font(look::SMALL_STRONG)
            .color(ink),
    );
    let words = match piece.locked {
        true => words.child(text("Locked").font(look::SMALL).color(p.faint)),
        false => words,
    };
    let look = el()
        .role("checkbox")
        .label(item.label.to_string())
        .checked(selected)
        .absolute(x, y)
        .size(w, h)
        .center()
        .radius(piece.radius)
        .fill(fill)
        .outline(if item.touched { 2.0 } else { 1.0 }, 0.0, edge)
        .child(words);
    let look = match piece.locked {
        true => look.disabled(true),
        false => look
            .focusable(true)
            .focus_ring(2.0, 2.0, p.accent)
            .on_press(move |s: &mut LassoStory| toggle(s, key)),
    };
    match item.touched {
        true => look.description(TOUCHED),
        false => look,
    }
}

fn canvas(p: Pal) -> Lasso<LassoStory, Vec<Piece>> {
    Lasso::new("canvas", lens!(LassoStory => items, lasso))
        .item(move |s, item| look_of(p, s, item))
        .rectangle(move |_| {
            el().radius(2.0)
                .fill(Color {
                    a: 0.18,
                    ..p.accent
                })
                .outline(1.0, 0.0, p.accent)
        })
        .selected(|s: &LassoStory| s.selected.clone())
        .selectable(|s: &LassoStory, key| !locked(s, key))
        .on_select(|s: &mut LassoStory, keys, _: &mut Tx| {
            if s.refuse {
                return false;
            }
            s.selected = keys;
            true
        })
}

fn view(s: &LassoStory, cx: &mut Cx<LassoStory>) -> El {
    let p = look::pal(cx);
    let (w, h) = s.layout.canvas;
    let surface = canvas(p)
        .view(s, cx, s.layout.name)
        .size(w, h)
        .radius(look::RADIUS)
        .fill(p.sunken)
        .outline(1.0, 0.0, p.line);
    let held = s.selected.join(", ");
    let refuse = match s.refuse {
        true => "Take selections",
        false => "Refuse selections",
    };
    let refuse = look::button(p, refuse)
        .key("refuse")
        .role("button")
        .label(refuse)
        .on_press(|s: &mut LassoStory| s.refuse = !s.refuse);
    let (first, last) = (
        s.layout.items[0].name,
        s.layout.items[s.layout.items.len() - 1].name,
    );
    let swap_words = format!("Swap {first} and {last}");
    let swap = look::button(p, &swap_words)
        .key("swap")
        .role("button")
        .label(swap_words)
        .focusable(true)
        .press_on_return()
        .on_press_tx(swap);
    let locked: Vec<&str> = (s.items.iter())
        .filter(|i| i.locked)
        .map(|i| i.name)
        .collect();
    let note = format!(
        "Drag on the canvas's empty space to draw a rectangle: the items it touches are selected \
         when you let go. Hold Shift as you press to add to the selection. Escape lets go. A drag \
         that starts on an item draws nothing. {} can't be selected. From the keyboard, Tab to an \
         item and press Space.",
        locked.join(" and "),
    );
    look::page(p, "Lasso", &note)
        .child(row().child(look::stop::<LassoStory>(p, "before", "Before")))
        .child(row().h(h).child(surface))
        .child(row().gap(8.0).child(refuse).child(swap))
        .child(
            look::readouts().child(
                row()
                    .gap(4.0)
                    .center_y()
                    .child(text("Selected").font(look::SMALL).color(p.muted))
                    .child(
                        el().key("selection")
                            .role("status")
                            .live_region(LiveRegion::Off)
                            .label(held.clone())
                            .child(text(held).font(look::SMALL_STRONG).color(p.text)),
                    ),
            ),
        )
}

fn pattern(s: &LassoStory) -> Pattern {
    Pattern::Lasso(Box::new(LassoPattern {
        surface_key: "canvas".into(),
        name: s.layout.name.into(),
        before_key: "before".into(),
        items: (s.items.iter())
            .map(|i| ExpectedLassoItem {
                key: format!("canvas/row/{}", i.name),
                name: i.name.into(),
                rect: i.rect.map(f64::from),
                selectable: !i.locked,
            })
            .collect(),
        rectangle_key: "canvas/lasso".into(),
        touched_description: TOUCHED.into(),
        selection_key: "selection".into(),
        refuse_key: "refuse".into(),
        swap_key: "swap".into(),
    }))
}

const SHAPE_KEYS: &[Step] = &[
    Step::key(Press::Tab, "Tab onto Circle"),
    Step::key(Press::Space, "Space selects Circle"),
    Step::key(Press::Tab, "Tab onto Square"),
    Step::key(Press::Space, "Space adds Square"),
    Step::key(Press::Tab, "Tab onto Dot"),
    Step::key(Press::Tab, "Tab onto Tile, past the locked Star"),
    Step::key(Press::Space, "Space adds Tile"),
    Step::key(Press::Tab, "Shift-Tab back onto Dot").shift(),
    Step::key(Press::Tab, "Shift-Tab back onto Square").shift(),
    Step::key(Press::Space, "Space takes Square out"),
];

const PHOTO_KEYS: &[Step] = &[
    Step::key(Press::Tab, "Tab onto Beach"),
    Step::key(Press::Space, "Space selects Beach"),
    Step::key(Press::Tab, "Tab onto Forest"),
    Step::key(Press::Tab, "Tab onto Meadow, past the locked City and Lake"),
    Step::key(Press::Space, "Space adds Meadow"),
    Step::key(Press::Tab, "Shift-Tab back onto Forest").shift(),
    Step::key(Press::Space, "Space adds Forest"),
];

pub static DEF: Def<LassoStory> = Def {
    path: "Direct manipulation/Lasso",
    init,
    view,
    poll: None,
    size: (1100.0, 680.0),
    widget: "canvas",
    variants: &[
        Variant {
            name: "Shapes",
            apply: |_| {},
            start: "before",
            script: SHAPE_KEYS,
            pattern: Some(pattern),
        },
        Variant {
            name: "Photos",
            apply: |s| *s = build(&PHOTOS),
            start: "before",
            script: PHOTO_KEYS,
            pattern: Some(pattern),
        },
    ],
};
