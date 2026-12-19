use rune::{Cx, El, LiveRegion, Tx, el, row, text};
use rune_ui_behaviors::testing::{ExpectedResizeBox, ExpectedResizeHandle, Pattern, ResizePattern};
use rune_ui_behaviors::{Resize, ResizeBoxView, ResizeHandleView, ResizeState, lens};
use ui_behaviors::resize::{Handle, Limits, Options, Resizable, Size};
use ui_behaviors::{Item, Rect};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

#[derive(Clone, Copy)]
pub struct Panel {
    name: &'static str,
    rect: Rect,
    locked: bool,
    limits: Limits,
}

struct Layout {
    name: &'static str,
    panels: &'static [Panel],
    area: (f64, f64),
    step: f64,
    large_step: Option<f64>,
    zoom: f64,
    move_handle: bool,
}

pub struct ResizeStory {
    panels: Vec<Panel>,
    resize: ResizeState<&'static str>,
    layout: &'static Layout,
    zoomed: bool,
    refuse: bool,
    slot: Slot,
}

staged!(ResizeStory);

impl Item for Panel {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.name
    }
    fn label(&self) -> &str {
        self.name
    }
    fn disabled(&self) -> bool {
        self.locked
    }
}

impl Resizable for Panel {
    fn rect(&self) -> Rect {
        self.rect
    }
    fn limits(&self) -> Limits {
        self.limits
    }
}

const fn panel(name: &'static str, rect: Rect, locked: bool, limits: Limits) -> Panel {
    Panel {
        name,
        rect,
        locked,
        limits,
    }
}

const fn limits(bounds: Rect, min: Size, max: Option<Size>, aspect: Option<f64>) -> Limits {
    Limits {
        bounds: Some(bounds),
        min,
        max,
        aspect,
    }
}

const FRAMES: Layout = Layout {
    name: "Canvas",
    panels: &[
        panel(
            "Frame",
            Rect::new(68.0, 40.0, 136.0, 96.0),
            false,
            limits(
                Rect::new(0.0, 0.0, 300.0, 240.0),
                Size::new(60.0, 40.0),
                Some(Size::new(200.0, 300.0)),
                None,
            ),
        ),
        panel(
            "Video",
            Rect::new(340.0, 60.0, 96.0, 54.0),
            false,
            limits(
                Rect::new(320.0, 0.0, 160.0, 240.0),
                Size::new(64.0, 36.0),
                Some(Size::new(144.0, 81.0)),
                Some(16.0 / 9.0),
            ),
        ),
        panel(
            "Caption",
            Rect::new(20.0, 256.0, 160.0, 32.0),
            true,
            limits(
                Rect::new(0.0, 250.0, 480.0, 50.0),
                Size::new(1.0, 1.0),
                None,
                None,
            ),
        ),
    ],
    area: (480.0, 300.0),
    step: 4.0,
    large_step: None,
    zoom: 0.5,
    move_handle: false,
};

const MOVE_HANDLES: Layout = Layout {
    move_handle: true,
    ..FRAMES
};

const WINDOWS: Layout = Layout {
    name: "Desktop",
    panels: &[
        panel(
            "Mail",
            Rect::new(20.0, 20.0, 160.0, 100.0),
            false,
            limits(
                Rect::new(0.0, 0.0, 300.0, 220.0),
                Size::new(100.0, 60.0),
                Some(Size::new(240.0, 400.0)),
                None,
            ),
        ),
        panel(
            "Photo",
            Rect::new(330.0, 40.0, 120.0, 90.0),
            false,
            limits(
                Rect::new(310.0, 0.0, 170.0, 220.0),
                Size::new(80.0, 60.0),
                Some(Size::new(160.0, 120.0)),
                Some(4.0 / 3.0),
            ),
        ),
        panel(
            "Notes",
            Rect::new(20.0, 240.0, 140.0, 44.0),
            true,
            limits(
                Rect::new(0.0, 230.0, 480.0, 70.0),
                Size::new(100.0, 40.0),
                None,
                None,
            ),
        ),
    ],
    area: (480.0, 300.0),
    step: 1.0,
    large_step: Some(16.0),
    zoom: 0.75,
    move_handle: false,
};

const SCOPE: &str = "desk";

fn build(layout: &'static Layout) -> ResizeStory {
    ResizeStory {
        panels: layout.panels.to_vec(),
        resize: ResizeState::new(ui_behaviors::Resize::new(Options {
            step: layout.step,
            large_step: layout.large_step,
        })),
        layout,
        zoomed: false,
        refuse: false,
        slot: Slot::default(),
    }
}

fn init() -> ResizeStory {
    build(&FRAMES)
}

fn look(p: Pal, view: &ResizeBoxView<'_, &'static str>) -> El {
    let fill = match view.disabled {
        true => p.sunken,
        false => p.surface,
    };
    let ink = if view.disabled { p.faint } else { p.text };
    let edge = match view.dragging {
        Some(_) => p.accent,
        None => p.line,
    };
    let size = format!("{} × {}", view.rect.w.round(), view.rect.h.round());
    row()
        .center()
        .gap(6.0)
        .radius(look::RADIUS)
        .fill(fill)
        .outline(1.0, 0.0, edge)
        .child(
            text(view.label.to_string())
                .font(look::SMALL_STRONG)
                .color(ink),
        )
        .child(text(size).font(look::SMALL).color(p.muted))
}

fn grip(p: Pal, view: &ResizeHandleView<'_, &'static str>) -> El {
    let (w, h) = match view.handle {
        Handle::North | Handle::South => (16.0, 4.0),
        Handle::East | Handle::West => (4.0, 16.0),
        Handle::Move => (0.0, 0.0),
        _ => (8.0, 8.0),
    };
    let ink = match (view.disabled, view.dragging) {
        (true, _) => p.faint,
        (false, true) => p.accent,
        (false, false) => p.muted,
    };
    row()
        .center()
        .radius(3.0)
        .focus_ring(2.0, 0.0, p.accent)
        .child(el().size(w, h).radius(2.0).fill(ink))
}

fn area(p: Pal, move_handle: bool) -> Resize<ResizeStory, Vec<Panel>> {
    let area = Resize::new(SCOPE, lens!(ResizeStory => panels, resize)).movable();
    let area = match move_handle {
        true => area.move_handle(),
        false => area,
    };
    area.item(move |_, view| look(p, view))
        .handle(move |_, view| grip(p, view))
        .scale(zoom)
        .on_resize(|s: &mut ResizeStory, key, rect, _, _: &mut Tx| {
            if s.refuse {
                return false;
            }
            if let Some(panel) = s.panels.iter_mut().find(|b| b.name == key) {
                panel.rect = rect;
            }
            true
        })
}

fn zoom(s: &ResizeStory) -> f64 {
    match s.zoomed {
        true => s.layout.zoom,
        false => 1.0,
    }
}

fn held(s: &ResizeStory) -> String {
    let held: Vec<String> = (s.panels.iter())
        .map(|b| {
            let r = b.rect;
            format!("{} {}, {}, {} by {}", b.name, r.x, r.y, r.w, r.h)
        })
        .collect();
    held.join("; ")
}

fn view(s: &ResizeStory, cx: &mut Cx<ResizeStory>) -> El {
    let p = look::pal(cx);
    let (w, h) = s.layout.area;
    let surface = area(p, s.layout.move_handle)
        .view(s, cx, s.layout.name)
        .size(w as f32, h as f32)
        .radius(look::RADIUS)
        .fill(p.sunken)
        .outline(1.0, 0.0, p.line)
        .scale(zoom(s) as f32)
        .origin(0.0, 0.0);
    let refuse = match s.refuse {
        true => "Take changes",
        false => "Refuse changes",
    };
    let refuse = look::button(p, refuse)
        .key("refuse")
        .role("button")
        .label(refuse)
        .on_press(|s: &mut ResizeStory| s.refuse = !s.refuse);
    let zoom_words = match s.zoomed {
        true => "Zoom 100%".to_owned(),
        false => format!("Zoom {}%", s.layout.zoom * 100.0),
    };
    let zoom = look::button(p, &zoom_words)
        .key("zoom")
        .role("button")
        .label(zoom_words.clone())
        .on_press(|s: &mut ResizeStory| s.zoomed = !s.zoomed);
    let large = s.layout.large_step.unwrap_or(s.layout.step * 10.0);
    let moves = match s.layout.move_handle {
        true => " Each box's first Tab stop is its Move handle, whose arrows move the box.",
        false => "",
    };
    let note = format!(
        "Drag a handle to resize a box, or drag the box to move it. Focus a handle and press \
         an arrow to move its edge {} points, or {large} with Shift. On an edge, Home and End \
         give the box its least and greatest size, and Page Up and Page Down move the edge \
         {large} points. Hold Shift while dragging a corner to keep the box's shape. Escape \
         during a drag puts it back. {} keeps its ratio, and {} is locked.{moves}",
        s.layout.step, s.layout.panels[1].name, s.layout.panels[2].name,
    );
    let held = held(s);
    look::page(p, "Resize", &note)
        .child(row().child(look::stop::<ResizeStory>(p, "before", "Before")))
        .child(row().h(h as f32).child(surface))
        .child(row().child(look::stop::<ResizeStory>(p, "after", "After")))
        .child(row().gap(8.0).child(refuse).child(zoom))
        .child(
            look::readouts().child(
                row()
                    .gap(4.0)
                    .center_y()
                    .child(text("Boxes").font(look::SMALL).color(p.muted))
                    .child(
                        el().key("boxes")
                            .role("status")
                            .live_region(LiveRegion::Off)
                            .label(held.clone())
                            .child(text(held).font(look::SMALL_STRONG).color(p.text)),
                    ),
            ),
        )
}

fn code(handle: Handle) -> &'static str {
    match handle {
        Handle::NorthWest => "nw",
        Handle::North => "n",
        Handle::NorthEast => "ne",
        Handle::East => "e",
        Handle::SouthEast => "se",
        Handle::South => "s",
        Handle::SouthWest => "sw",
        Handle::West => "w",
        Handle::Move => "move",
    }
}

fn place(handle: Handle) -> &'static str {
    match handle {
        Handle::NorthWest => "top left",
        Handle::North => "top",
        Handle::NorthEast => "top right",
        Handle::East => "right",
        Handle::SouthEast => "bottom right",
        Handle::South => "bottom",
        Handle::SouthWest => "bottom left",
        Handle::West => "left",
        Handle::Move => "box",
    }
}

fn pattern(s: &ResizeStory) -> Pattern {
    let layout = s.layout;
    Pattern::Resize(Box::new(ResizePattern {
        area_key: SCOPE.into(),
        name: layout.name.into(),
        before_key: "before".into(),
        after_key: "after".into(),
        boxes: (s.panels.iter())
            .map(|b| {
                let (r, l) = (b.rect, b.limits);
                let bounds = l.bounds.unwrap_or_default();
                ExpectedResizeBox {
                    key: format!("{SCOPE}/row/{}", b.name),
                    name: b.name.into(),
                    rect: (r.x, r.y, r.w, r.h),
                    enabled: !b.locked,
                    handles: (layout.move_handle.then_some(Handle::Move).into_iter())
                        .chain(Handle::EDGES_AND_CORNERS)
                        .map(|h| ExpectedResizeHandle {
                            key: format!("{SCOPE}/row/{}/{}", b.name, code(h)),
                            name: match h {
                                Handle::Move => "Move".into(),
                                _ => format!("Resize {}", place(h)),
                            },
                            handle: h,
                        })
                        .collect(),
                    bounds: [bounds.x, bounds.y, bounds.right(), bounds.bottom()],
                    min: (l.min.w, l.min.h),
                    max: l.max.map(|m| (m.w, m.h)),
                    aspect: l.aspect,
                }
            })
            .collect(),
        step: layout.step,
        large_step: layout.large_step.unwrap_or(layout.step * 10.0),
        movable: true,
        boxes_key: "boxes".into(),
        refuse_key: "refuse".into(),
        zoom_key: "zoom".into(),
        zoom: layout.zoom,
    }))
}

const FRAME_KEYS: &[Step] = &[
    Step::key(Press::Tab, "Tab onto the frame's top left corner"),
    Step::key(Press::Up, "Up moves its top edge 4 points up"),
    Step::key(Press::Left, "Left moves its left edge 4 points left"),
    Step::key(Press::Tab, "Tab onto the top edge"),
    Step::key(Press::Left, "Left on the top edge moves nothing"),
    Step::key(Press::Down, "Down moves the top edge back down"),
    Step::key(Press::Tab, "Tab onto the top right corner"),
    Step::key(Press::Tab, "Tab onto the right edge"),
    Step::key(Press::Right, "Shift with Right widens the frame 40 points").shift(),
    Step::key(Press::Right, "Shift with Right stops at its greatest width").shift(),
    Step::key(Press::Home, "Home gives the frame its least width"),
];

const MOVE_KEYS: &[Step] = &[
    Step::key(Press::Tab, "Tab onto the frame's Move handle"),
    Step::key(Press::Right, "Right moves the frame 4 points right"),
    Step::key(Press::Up, "Shift with Up moves it to the top of its bounds").shift(),
    Step::key(Press::Up, "Shift with Up moves it no further").shift(),
    Step::key(Press::Tab, "Tab onto its top left corner"),
    Step::key(Press::Down, "Down moves its top edge 4 points down"),
];

const WINDOW_KEYS: &[Step] = &[
    Step::key(Press::Tab, "Tab onto Mail's top left corner"),
    Step::key(Press::Tab, "Tab onto the top edge"),
    Step::key(Press::Tab, "Tab onto the top right corner"),
    Step::key(Press::Tab, "Tab onto the right edge"),
    Step::key(Press::Tab, "Tab onto the bottom right corner"),
    Step::key(Press::Down, "Down makes Mail 1 point taller"),
    Step::key(Press::Right, "Shift with Right widens it 16 points").shift(),
    Step::key(Press::Right, "Alt with Right moves nothing").alt(),
];

pub static DEF: Def<ResizeStory> = Def {
    path: "Direct manipulation/Resize",
    init,
    view,
    poll: None,
    size: (1100.0, 680.0),
    widget: SCOPE,
    variants: &[
        Variant {
            name: "Frames",
            apply: |_| {},
            start: "before",
            script: FRAME_KEYS,
            pattern: Some(pattern),
        },
        Variant {
            name: "Windows",
            apply: |s| *s = build(&WINDOWS),
            start: "before",
            script: WINDOW_KEYS,
            pattern: Some(pattern),
        },
        Variant {
            name: "Move handles",
            apply: |s| *s = build(&MOVE_HANDLES),
            start: "before",
            script: MOVE_KEYS,
            pattern: Some(pattern),
        },
    ],
};
