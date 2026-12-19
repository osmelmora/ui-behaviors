//! An image cropper made from a `Resize` that holds the crop as its one box, and the crop math of
//! `ui_behaviors::crop`, as that module's docs say. The photo is drawn, so the gallery needs no
//! image file. No WAI-ARIA pattern covers a cropper, and the resize's check needs boxes of three
//! kinds, so the playground's tests check this story.

use std::borrow::Cow;

use rune::{Color, Cx, El, Key, KeyEvent, LiveRegion, Tx, el, row, text};
use rune_ui_behaviors::{Resize, ResizeBoxView, ResizeHandleView, ResizeState, lens};
use ui_behaviors::crop::{Crop, CropLimits, CropView, Cropping, Turn};
use ui_behaviors::resize::{Boxes, Commit, Handle, Limits, Options, Size};
use ui_behaviors::{Collection, Orientation, Rect};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

const SCOPE: &str = "cropper";
const VIEWPORT: Size = Size::new(400.0, 300.0);

struct Setup {
    photo: Size,
    limits: CropLimits,
}

/// A photo drawn at half its size, whose crop takes any shape.
const FREE: Setup = Setup {
    photo: Size::new(800.0, 600.0),
    limits: CropLimits {
        aspect: None,
        min: Size::new(1.0, 1.0),
        max_zoom: 10.0,
    },
};

/// A phone's photo drawn at a tenth of its size, cropped at 16:9 and at least 1600 by 900.
const WIDE: Setup = Setup {
    photo: Size::new(4000.0, 3000.0),
    limits: CropLimits {
        aspect: Some(16.0 / 9.0),
        min: Size::new(1600.0, 900.0),
        max_zoom: 10.0,
    },
};

/// The photo and its crop, as the resize's one box.
struct Photo {
    cropping: Cropping,
    crop: Crop,
}

impl Photo {
    fn view(&self) -> CropView {
        (self.cropping)
            .view(self.crop, VIEWPORT)
            .expect("the viewport has room")
    }
}

impl Collection for Photo {
    type Key = &'static str;
    fn len(&self) -> usize {
        1
    }
    fn key(&self, _: usize) -> &'static str {
        "crop"
    }
    fn label(&self, _: usize) -> Cow<'_, str> {
        Cow::Borrowed("Crop")
    }
}

impl Boxes for Photo {
    fn rect(&self, _: usize) -> Rect {
        self.view().crop
    }
    fn limits(&self, _: usize) -> Limits {
        self.view().limits()
    }
}

pub struct CropStory {
    photo: Photo,
    resize: ResizeState<&'static str>,
    slot: Slot,
}

staged!(CropStory);

impl CropStory {
    /// Holds `crop`, and moves the arrows' step with the scale, which a turn changes. A drag
    /// still open drops, as its draft is in the view from before the change: `ResizeState` has
    /// no cancel, so the resize starts again with no press. Whether the crop changed.
    fn take(&mut self, crop: Crop) -> bool {
        if crop == self.photo.crop {
            return false;
        }
        self.photo.crop = crop;
        let options = options(&self.photo);
        match self.resize.model().drag_id() {
            Some(_) => self.resize = ResizeState::new(ui_behaviors::Resize::new(options)),
            None => self.resize.set_options(options),
        }
        true
    }

    /// Takes `crop` from a key or a button, and says `words` when it changed.
    fn change(&mut self, crop: Crop, words: impl FnOnce(&Crop) -> String, tx: &mut Tx) {
        if self.take(crop) {
            tx.announce(words(&crop), LiveRegion::Assertive);
        }
    }

    fn zoom_by(&mut self, factor: f64, tx: &mut Tx) {
        let (c, crop) = (self.photo.cropping, self.photo.crop);
        self.change(c.zoomed(crop, c.zoom(crop) * factor), resized, tx);
    }

    fn turn(&mut self, clockwise: bool, tx: &mut Tx) {
        let (c, crop) = (self.photo.cropping, self.photo.crop);
        let words = match clockwise {
            true => "Photo turned a quarter clockwise.",
            false => "Photo turned a quarter back.",
        };
        self.change(c.turned(crop, clockwise), |c| placed(words, c), tx);
    }

    fn flip(&mut self, axis: Orientation, tx: &mut Tx) {
        let (c, crop) = (self.photo.cropping, self.photo.crop);
        let words = match axis {
            Orientation::Horizontal => "Photo flipped left to right.",
            Orientation::Vertical => "Photo flipped top to bottom.",
        };
        self.change(c.flipped(crop, axis), |c| placed(words, c), tx);
    }
}

fn options(photo: &Photo) -> Options {
    Options {
        step: photo.view().step,
        large_step: None,
    }
}

fn build(setup: &'static Setup) -> CropStory {
    let cropping = Cropping::new(setup.photo, setup.limits).expect("a photo of whole pixels");
    let photo = Photo {
        cropping,
        crop: cropping.start(),
    };
    CropStory {
        resize: ResizeState::new(ui_behaviors::Resize::new(options(&photo))),
        photo,
        slot: Slot::default(),
    }
}

fn resized(crop: &Crop) -> String {
    format!("Crop resized to {} by {}.", crop.rect.w, crop.rect.h)
}

/// `words`, then where the crop is now, as a turn and a flip move it.
fn placed(words: &str, crop: &Crop) -> String {
    let r = crop.rect;
    format!("{words} Crop {} by {} at {}, {}.", r.w, r.h, r.x, r.y)
}

/// `+` and `-` zoom, and `R` turns the photo, Shift with `R` back, with no Alt, ⌘, Control or
/// Logo, as vercel leaves Meta's. The handles leave them to the area, as they leave every key but
/// their own.
fn keys(s: &mut CropStory, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let mods = &ev.mods;
    let Key::Text(typed) = &ev.key else {
        return false;
    };
    if mods.alt || mods.cmd || mods.ctrl || mods.logo {
        return false;
    }
    match typed.as_str() {
        "+" | "=" => s.zoom_by(1.25, tx),
        "-" | "_" => s.zoom_by(0.8, tx),
        "r" | "R" => s.turn(!mods.shift, tx),
        _ => return false,
    }
    true
}

fn cropper(p: Pal) -> Resize<CropStory, Photo> {
    Resize::new(SCOPE, lens!(CropStory => photo, resize))
        .move_handle()
        .item(|_, view| frame(view))
        .handle(move |_, view| grip(p, view))
        .on_resize(|s: &mut CropStory, _, rect, _, _: &mut Tx| {
            let view = s.photo.view();
            let crop = Crop {
                rect: view.to_pixels(rect),
                ..s.photo.crop
            };
            let crop = s.photo.cropping.limited(crop);
            s.take(crop)
        })
        .message(
            |s: &CropStory, commit: &Commit<&'static str>, label: &str| {
                let r = s.photo.crop.rect;
                match commit.handle {
                    Handle::Move => format!("{label} moved to {}, {}.", r.x, r.y),
                    _ => format!("{label} resized to {} by {}.", r.w, r.h),
                }
            },
        )
}

/// The handles' outline, dark on the photo in either appearance.
const INK: Color = Color {
    r: 0.1,
    g: 0.1,
    b: 0.12,
    a: 1.0,
};

/// The crop's outline and its thirds.
fn frame(view: &ResizeBoxView<'_, &'static str>) -> El {
    let (w, h) = (view.rect.w as f32, view.rect.h as f32);
    let line = |x: f32, y: f32, lw: f32, lh: f32| {
        el().absolute(x, y)
            .size(lw, lh)
            .fill(Color::WHITE.alpha(0.5))
            .a11y_hidden()
    };
    el().outline(1.5, 0.0, Color::WHITE)
        .child(line(w / 3.0, 0.0, 1.0, h))
        .child(line(2.0 * w / 3.0, 0.0, 1.0, h))
        .child(line(0.0, h / 3.0, w, 1.0))
        .child(line(0.0, 2.0 * h / 3.0, w, 1.0))
}

fn grip(p: Pal, view: &ResizeHandleView<'_, &'static str>) -> El {
    let (w, h) = match view.handle {
        Handle::North | Handle::South => (18.0, 4.0),
        Handle::East | Handle::West => (4.0, 18.0),
        Handle::Move => (0.0, 0.0),
        _ => (9.0, 9.0),
    };
    let ink = match view.dragging {
        true => p.accent,
        false => Color::WHITE,
    };
    row()
        .center()
        .radius(3.0)
        .focus_ring(2.0, 0.0, p.accent)
        .child(el().size(w, h).radius(2.0).fill(ink).outline(1.0, 0.0, INK))
}

/// One shape of the drawn photo, upright, in fractions of its width and height: the box it fills,
/// its color, and whether it is round. A round shape's box is square in pixels on a 4:3 photo.
struct Shape {
    at: [f64; 4],
    color: Color,
    round: bool,
}

const fn shape(at: [f64; 4], (r, g, b): (f32, f32, f32), round: bool) -> Shape {
    Shape {
        at,
        color: Color { r, g, b, a: 1.0 },
        round,
    }
}

/// Hills under a sun, with a tree on the right, so a turn and a flip show.
const SCENE: &[Shape] = &[
    shape([0.0, 0.0, 1.0, 1.0], (0.62, 0.8, 0.96), false),
    shape([0.1, 0.1, 0.15, 0.2], (0.99, 0.83, 0.3), true),
    shape([0.55, 0.12, 0.24, 0.1], (0.98, 0.98, 1.0), true),
    shape([0.3, 0.52, 0.7, 0.36], (0.42, 0.66, 0.4), true),
    shape([0.0, 0.7, 1.0, 0.3], (0.33, 0.58, 0.32), false),
    shape([0.81, 0.48, 0.03, 0.24], (0.45, 0.31, 0.2), false),
    shape([0.745, 0.3, 0.15, 0.2], (0.2, 0.45, 0.25), true),
];

/// Where `at`, in fractions of the upright photo, shows on the photo turned and flipped as `crop`
/// says, in fractions of the photo as it shows.
fn turned_box(crop: &Crop, [u, v, w, h]: [f64; 4]) -> [f64; 4] {
    let [u, v, w, h] = match crop.turn {
        Turn::None => [u, v, w, h],
        Turn::Quarter => [1.0 - v - h, u, h, w],
        Turn::Half => [1.0 - u - w, 1.0 - v - h, w, h],
        Turn::ThreeQuarters => [v, 1.0 - u - w, h, w],
    };
    let u = if crop.flip_x { 1.0 - u - w } else { u };
    let v = if crop.flip_y { 1.0 - v - h } else { v };
    [u, v, w, h]
}

fn photo(crop: &Crop, at: Rect) -> El {
    let shapes = SCENE.iter().map(|s| {
        let [u, v, w, h] = turned_box(crop, s.at);
        let (w, h) = ((w * at.w) as f32, (h * at.h) as f32);
        let radius = if s.round { w.min(h) / 2.0 } else { 0.0 };
        el().absolute((u * at.w) as f32, (v * at.h) as f32)
            .size(w, h)
            .radius(radius)
            .fill(s.color)
    });
    el().key("photo")
        .absolute(at.x as f32, at.y as f32)
        .size(at.w as f32, at.h as f32)
        .children(shapes)
        .a11y_hidden()
}

/// The photo outside the crop, dimmed.
fn shade(photo: Rect, crop: Rect) -> impl Iterator<Item = El> {
    let dim = |x: f64, y: f64, w: f64, h: f64| {
        el().absolute(x as f32, y as f32)
            .size(w.max(0.0) as f32, h.max(0.0) as f32)
            .fill(Color::BLACK.alpha(0.45))
            .a11y_hidden()
    };
    [
        dim(photo.x, photo.y, photo.w, crop.y - photo.y),
        dim(
            photo.x,
            crop.bottom(),
            photo.w,
            photo.bottom() - crop.bottom(),
        ),
        dim(photo.x, crop.y, crop.x - photo.x, crop.h),
        dim(crop.right(), crop.y, photo.right() - crop.right(), crop.h),
    ]
    .into_iter()
}

fn held(photo: &Photo) -> String {
    let crop = photo.crop;
    let r = crop.rect;
    let turn = match crop.turn {
        Turn::None => "upright",
        Turn::Quarter => "turned 90°",
        Turn::Half => "turned 180°",
        Turn::ThreeQuarters => "turned 270°",
    };
    let flips = match (crop.flip_x, crop.flip_y) {
        (false, false) => "",
        (true, false) => ", flipped left to right",
        (false, true) => ", flipped top to bottom",
        (true, true) => ", flipped both ways",
    };
    let zoom = photo.cropping.zoom(crop);
    format!(
        "{} by {} at {}, {}, zoom {zoom:.2}, {turn}{flips}",
        r.w, r.h, r.x, r.y
    )
}

fn button(
    p: Pal,
    key: &'static str,
    words: &'static str,
    press: fn(&mut CropStory, &mut Tx),
) -> El {
    look::button(p, words)
        .key(key)
        .role("button")
        .label(words)
        .on_press(press)
}

fn view(s: &CropStory, cx: &mut Cx<CropStory>) -> El {
    let p = look::pal(cx);
    let view = s.photo.view();
    let drawn = match s.resize.model().draft() {
        Some(draft) => draft.rect,
        None => view.crop,
    };
    let (w, h) = (VIEWPORT.w as f32, VIEWPORT.h as f32);
    let area = cropper(p)
        .view(s, cx, "Photo")
        .on_key(keys)
        .absolute(0.0, 0.0)
        .size(w, h);
    let stage = el()
        .key("stage")
        .size(w, h)
        .radius(look::RADIUS)
        .fill(p.sunken)
        .child(photo(&s.photo.crop, view.photo))
        .children(shade(view.photo, drawn))
        .child(area);
    let pixels = (1.0 / view.scale).round().max(1.0);
    let note = format!(
        "Drag the crop to move it, or a handle to resize it. Escape during a drag puts it back. \
         The crop's first Tab stop is its Move handle. An arrow on it moves the crop {} pixels, \
         one point on screen, or ten times as far with Shift. + and - zoom about the crop's \
         middle, R turns the photo a quarter, and Shift with R turns it back.",
        pixels,
    );
    let held = held(&s.photo);
    look::page(p, "Image cropper", &note)
        .child(row().child(look::stop::<CropStory>(p, "before", "Before")))
        .child(row().h(h).child(stage))
        .child(
            row()
                .gap(8.0)
                .child(button(p, "zoom-out", "Zoom out", |s, tx| {
                    s.zoom_by(0.8, tx)
                }))
                .child(button(p, "zoom-in", "Zoom in", |s, tx| s.zoom_by(1.25, tx)))
                .child(button(p, "turn-left", "Turn left", |s, tx| {
                    s.turn(false, tx)
                }))
                .child(button(p, "turn-right", "Turn right", |s, tx| {
                    s.turn(true, tx)
                }))
                .child(button(p, "flip-x", "Flip left to right", |s, tx| {
                    s.flip(Orientation::Horizontal, tx)
                }))
                .child(button(p, "flip-y", "Flip top to bottom", |s, tx| {
                    s.flip(Orientation::Vertical, tx)
                })),
        )
        .child(
            look::readouts().child(
                row()
                    .gap(4.0)
                    .center_y()
                    .child(text("Crop").font(look::SMALL).color(p.muted))
                    .child(
                        el().key("held")
                            .role("status")
                            .live_region(LiveRegion::Off)
                            .label(held.clone())
                            .child(text(held).font(look::SMALL_STRONG).color(p.text)),
                    ),
            ),
        )
}

const FREE_KEYS: &[Step] = &[
    Step::key(Press::Tab, "Tab onto the crop's Move handle"),
    Step::key(Press::Right, "Right moves the crop 2 pixels right"),
    Step::key(Press::Down, "Shift with Down moves it 20 pixels down").shift(),
    Step::key(Press::Text("+"), "Plus zooms in about the crop's middle"),
    Step::key(Press::Text("r"), "R turns the photo a quarter clockwise"),
    Step::key(Press::Text("R"), "Shift with R turns it back").shift(),
    Step::key(Press::Tab, "Tab onto the crop's top left corner"),
    Step::key(Press::Up, "Up moves its top edge up"),
];

const WIDE_KEYS: &[Step] = &[
    Step::key(Press::Tab, "Tab onto the crop's Move handle"),
    Step::key(
        Press::Left,
        "Shift with Left moves the crop 100 pixels left",
    )
    .shift(),
    Step::key(Press::Tab, "Tab onto its top left corner"),
    Step::key(Press::Tab, "Tab onto its top edge"),
    Step::key(
        Press::Home,
        "Home gives the crop its least size, 1600 by 900",
    ),
    Step::key(
        Press::Text("-"),
        "Minus zooms out about its middle, at 16:9",
    ),
];

pub static DEF: Def<CropStory> = Def {
    path: "Direct manipulation/Image cropper",
    init: || build(&FREE),
    view,
    poll: None,
    size: (1100.0, 680.0),
    widget: SCOPE,
    variants: &[
        Variant {
            name: "Free",
            apply: |_| {},
            start: "before",
            script: FREE_KEYS,
            pattern: None,
        },
        Variant {
            name: "16:9 with a least size",
            apply: |s| *s = build(&WIDE),
            start: "before",
            script: WIDE_KEYS,
            pattern: None,
        },
    ],
};
