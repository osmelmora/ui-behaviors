use rune::{Cx, El, LiveRegion, Tx, el, row, text};
use rune_ui_behaviors::testing::{Pattern, ViewportPattern};
use rune_ui_behaviors::{Move, MoveItemView, Viewport, lens};
use ui_behaviors::moving::Piece;
use ui_behaviors::{Item, Point, Rect};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

#[derive(Clone, Copy)]
pub struct Note {
    name: &'static str,
    at: Point,
}

pub struct ViewportStory {
    view: ui_behaviors::Viewport,
    notes: Vec<Note>,
    moving: ui_behaviors::Move<&'static str>,
    slot: Slot,
}

staged!(ViewportStory);

impl Item for Note {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.name
    }
    fn label(&self) -> &str {
        self.name
    }
}

impl Piece for Note {
    fn position(&self) -> Point {
        self.at
    }
}

const NAME: &str = "Whiteboard";
const PANE: (f32, f32) = (560.0, 320.0);
const NOTE: (f64, f64) = (120.0, 56.0);
const CANVAS: (f32, f32) = (1600.0, 1000.0);
/// The last note is out of the pane until the canvas pans to it.
const NOTES: [(&str, f64, f64); 4] = [
    ("Idea", 40.0, 40.0),
    ("Plan", 220.0, 130.0),
    ("Draft", 400.0, 60.0),
    ("Ship", 1180.0, 760.0),
];

fn init() -> ViewportStory {
    ViewportStory {
        view: ui_behaviors::Viewport::default(),
        notes: NOTES
            .map(|(name, x, y)| Note {
                name,
                at: Point::new(x, y),
            })
            .to_vec(),
        moving: ui_behaviors::Move::default(),
        slot: Slot::default(),
    }
}

fn viewport() -> Viewport<ViewportStory> {
    Viewport::new("whiteboard", lens!(ViewportStory => view))
}

fn row_key(note: &str) -> String {
    format!("notes/row/{note}")
}

fn note(p: Pal, item: &MoveItemView<'_, &'static str>) -> El {
    let look = row()
        .size(NOTE.0 as f32, NOTE.1 as f32)
        .center()
        .radius(look::RADIUS)
        .fill(p.surface)
        .outline(1.0, 0.0, p.line)
        .focus_ring(2.0, 2.0, p.accent)
        .child(
            text(item.label.to_string())
                .font(look::SMALL_STRONG)
                .color(p.text),
        );
    let look = match item.dragging {
        true => look.shadow(4.0, 12.0, p.scrim).opacity(0.9),
        false => look,
    };
    viewport().item(&row_key(item.key), look)
}

fn notes(p: Pal) -> Move<ViewportStory, Vec<Note>> {
    Move::new("notes", lens!(ViewportStory => notes, moving))
        .item(move |_, item| note(p, item))
        .scale(|s| s.view.zoom())
        .on_move(|s: &mut ViewportStory, moved, _, _: &mut Tx| {
            for (key, to) in moved {
                if let Some(note) = s.notes.iter_mut().find(|n| n.name == key) {
                    note.at = to;
                }
            }
            true
        })
}

/// The rect around every note.
fn content(notes: &[Note]) -> Rect {
    let min = |of: fn(&Note) -> f64| notes.iter().map(of).fold(f64::INFINITY, f64::min);
    let max = |of: fn(&Note) -> f64| notes.iter().map(of).fold(f64::NEG_INFINITY, f64::max);
    let (x, y) = (min(|n| n.at.x), min(|n| n.at.y));
    let (right, bottom) = (max(|n| n.at.x + NOTE.0), max(|n| n.at.y + NOTE.1));
    Rect::new(x, y, right - x, bottom - y)
}

fn control(p: Pal, key: &str, words: &str, press: fn(&mut ViewportStory, &mut Tx)) -> El {
    look::button(p, words)
        .key(key)
        .role("button")
        .label(words.to_owned())
        .on_press(press)
}

fn view(s: &ViewportStory, cx: &mut Cx<ViewportStory>) -> El {
    let p = look::pal(cx);
    let canvas = notes(p).view(s, cx, "Notes").size(CANVAS.0, CANVAS.1);
    let pane = viewport()
        .view(s, cx, NAME, canvas)
        .size(PANE.0, PANE.1)
        .radius(look::RADIUS)
        .fill(p.sunken)
        .outline(1.0, 0.0, p.line)
        .focus_ring(2.0, 2.0, p.accent);
    let zoom = format!("{}%", (s.view.zoom() * 100.0).round());
    look::page(
        p,
        "Viewport",
        "Drag the board or scroll on it to pan, and pinch or hold ⌘ while scrolling to zoom. On \
         the keyboard, +, - and 0 zoom. Tab to Ship, which starts out of sight, and the board \
         pans to it. Drag a note to move it at any zoom.",
    )
    .child(row().child(look::stop::<ViewportStory>(p, "before", "Before")))
    .child(row().child(pane))
    .child(
        row()
            .gap(8.0)
            .child(control(p, "out", "Zoom out", |_, tx| {
                viewport().zoom_by(0.8, tx);
            }))
            .child(control(p, "in", "Zoom in", |_, tx| {
                viewport().zoom_by(1.25, tx);
            }))
            .child(control(p, "fit", "Show all notes", |s, tx| {
                viewport().fit(content(&s.notes), tx);
            })),
    )
    .child(
        look::readouts().child(
            row()
                .gap(4.0)
                .center_y()
                .child(text("Zoom").font(look::SMALL).color(p.muted))
                .child(
                    el().key("zoom")
                        .role("status")
                        .live_region(LiveRegion::Off)
                        .label(zoom.clone())
                        .child(text(zoom).font(look::SMALL_STRONG).color(p.text)),
                ),
        ),
    )
}

fn pattern(_: &ViewportStory) -> Pattern {
    Pattern::Viewport(Box::new(ViewportPattern {
        before_key: "before".into(),
        pane_key: "whiteboard".into(),
        name: NAME.into(),
        item_key: row_key("Ship"),
        zoom_words: ["Zoom 125%", "Zoom 100%", "Zoom 80%"].map(Into::into),
    }))
}

const KEYS: &[Step] = &[
    Step::key(Press::Tab, "Tab onto the board"),
    Step::key(Press::Text("+"), "+ zooms in to 125%"),
    Step::key(Press::Text("+"), "+ zooms in again"),
    Step::key(Press::Text("0"), "0 goes back to 100%"),
    Step::key(Press::Text("-"), "- zooms out to 80%"),
    Step::key(Press::Tab, "Tab onto Idea"),
    Step::key(Press::Tab, "Tab onto Plan"),
    Step::key(Press::Tab, "Tab onto Draft"),
    Step::key(Press::Tab, "Tab onto Ship, and the board pans to it"),
    Step::key(Press::Left, "Alt with Left moves Ship at this zoom").alt(),
    Step::key(Press::Text("0"), "0 goes back to 100%"),
];

pub static DEF: Def<ViewportStory> = Def {
    path: "Direct manipulation/Viewport",
    init,
    view,
    poll: None,
    size: (1100.0, 680.0),
    widget: "whiteboard",
    variants: &[Variant {
        name: "Whiteboard",
        apply: |_| {},
        start: "before",
        script: KEYS,
        pattern: Some(pattern),
    }],
};
