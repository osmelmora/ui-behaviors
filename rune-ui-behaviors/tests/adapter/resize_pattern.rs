use rune::{Cx, El, Env, KeyEvent, Runtime, Tx, col, el};
use rune_ui_behaviors::testing::{
    ExpectedResizeBox, ExpectedResizeHandle, Pattern, PatternError, ResizePattern, check_pattern,
};
use rune_ui_behaviors::{Resize, ResizeState, lens};
use ui_behaviors::resize::{Handle, Limits, Options, Resizable, Size};
use ui_behaviors::{Item, Rect, Resize as Model};

const FRAME: f64 = 1.0 / 60.0;
const AREA: (f32, f32) = (480.0, 320.0);
const ZOOM: f64 = 0.5;

#[derive(Clone, Copy)]
struct Frame {
    name: &'static str,
    rect: Rect,
    locked: bool,
    limits: Limits,
}

impl Item for Frame {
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

impl Resizable for Frame {
    fn rect(&self) -> Rect {
        self.rect
    }
    fn limits(&self) -> Limits {
        self.limits
    }
}

struct App {
    boxes: Vec<Frame>,
    resize: ResizeState<&'static str>,
    movable: bool,
    move_handle: bool,
    refuse: bool,
    zoom: f64,
    unhandled: Option<Frame>,
}

fn stop(key: &'static str) -> El {
    el().key(key)
        .size(40.0, 20.0)
        .label(key)
        .focusable(true)
        .on_key(|_: &mut App, _: &KeyEvent, _: &mut Tx| false)
}

const HANDLES: &[Handle] = &Handle::EDGES_AND_CORNERS;

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let mut area = Resize::new("area", lens!(App => boxes, resize))
        .handles(HANDLES)
        .scale(|s: &App| s.zoom)
        .on_resize(|s: &mut App, key, rect, _, _: &mut Tx| {
            if s.refuse {
                return false;
            }
            s.boxes.iter_mut().find(|b| b.name == key).unwrap().rect = rect;
            true
        });
    if s.movable {
        area = area.movable();
    }
    if s.move_handle {
        area = area.move_handle();
    }
    let mut area = area
        .view(s, cx, "Desk")
        .size(AREA.0, AREA.1)
        .scale(s.zoom as f32)
        .origin(0.0, 0.0);
    if let Some(b) = s.unhandled {
        let r = b.rect;
        area = area.child(
            el().key(format!("area/row/{}", b.name))
                .role("group")
                .label(b.name)
                .absolute(r.x as f32, r.y as f32)
                .size(r.w as f32, r.h as f32),
        );
    }
    let held: Vec<String> = (s.boxes.iter().chain(&s.unhandled))
        .map(|b| {
            let r = b.rect;
            format!("{} {}, {}, {} by {}", b.name, r.x, r.y, r.w, r.h)
        })
        .collect();
    col()
        .size(640.0, 520.0)
        .child(stop("before"))
        .child(el().w(AREA.0).h(AREA.1).child(area))
        .child(stop("after"))
        .child(el().key("boxes").role("status").label(held.join("; ")))
        .child(
            el().key("refuse")
                .size(40.0, 20.0)
                .label("Refuse changes")
                .on_press(|s: &mut App| s.refuse = !s.refuse),
        )
        .child(el().key("zoom").size(40.0, 20.0).label("Zoom").on_press(
            |s: &mut App, tx: &mut Tx| {
                tx.instant();
                s.zoom = if s.zoom == 1.0 { ZOOM } else { 1.0 };
            },
        ))
}

fn desk() -> Vec<Frame> {
    let frame = Frame {
        name: "Frame",
        rect: Rect::new(68.0, 40.0, 136.0, 96.0),
        locked: false,
        limits: Limits {
            bounds: Some(Rect::new(0.0, 0.0, 300.0, 240.0)),
            min: Size::new(60.0, 40.0),
            max: Some(Size::new(200.0, 300.0)),
            aspect: None,
        },
    };
    let video = Frame {
        name: "Video",
        rect: Rect::new(340.0, 60.0, 96.0, 54.0),
        locked: false,
        limits: Limits {
            bounds: Some(Rect::new(320.0, 0.0, 160.0, 240.0)),
            min: Size::new(64.0, 36.0),
            max: Some(Size::new(144.0, 81.0)),
            aspect: Some(16.0 / 9.0),
        },
    };
    let notes = Frame {
        name: "Notes",
        rect: Rect::new(20.0, 260.0, 120.0, 50.0),
        locked: true,
        limits: Limits {
            bounds: Some(Rect::new(0.0, 250.0, 480.0, 70.0)),
            ..Limits::default()
        },
    };
    vec![frame, video, notes]
}

fn run(boxes: Vec<Frame>, options: Options, movable: bool) -> Runtime<App> {
    let app = App {
        boxes,
        resize: ResizeState::new(Model::new(options)),
        movable,
        move_handle: false,
        refuse: false,
        zoom: 1.0,
        unhandled: None,
    };
    let mut rt = Runtime::new(app, view, (640.0, 520.0), Env::default());
    rt.frame(FRAME);
    rt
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

fn pattern(boxes: &[Frame], step: f64, large_step: f64, movable: bool) -> ResizePattern {
    ResizePattern {
        area_key: "area".into(),
        name: "Desk".into(),
        before_key: "before".into(),
        after_key: "after".into(),
        boxes: (boxes.iter())
            .map(|b| {
                let r = b.rect;
                let l = b.limits;
                let bounds = l.bounds.unwrap_or_default();
                ExpectedResizeBox {
                    key: format!("area/row/{}", b.name),
                    name: b.name.into(),
                    rect: (r.x, r.y, r.w, r.h),
                    enabled: !b.locked,
                    handles: (HANDLES.iter())
                        .map(|&h| ExpectedResizeHandle {
                            key: format!("area/row/{}/{}", b.name, code(h)),
                            name: format!("Resize {}", place(h)),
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
        step,
        large_step,
        movable,
        boxes_key: "boxes".into(),
        refuse_key: "refuse".into(),
        zoom_key: "zoom".into(),
        zoom: ZOOM,
    }
}

/// `p` with a Move handle first on each box.
fn with_move_handles(mut p: ResizePattern) -> ResizePattern {
    for b in &mut p.boxes {
        let mover = ExpectedResizeHandle {
            key: format!("{}/move", b.key),
            name: "Move".into(),
            handle: Handle::Move,
        };
        b.handles.insert(0, mover);
    }
    p
}

fn moving_desk(move_handle: bool) -> Runtime<App> {
    let options = Options {
        step: 4.0,
        large_step: None,
    };
    let mut rt = run(desk(), options, true);
    rt.update(move |s, _| s.move_handle = move_handle);
    rt.frame(FRAME);
    rt
}

#[test]
fn a_desk_of_a_frame_a_video_and_locked_notes_passes() {
    let boxes = desk();
    let options = Options {
        step: 4.0,
        large_step: None,
    };
    let mut rt = run(boxes.clone(), options, true);
    let p = pattern(&boxes, 4.0, 40.0, true);
    let report = check_pattern(&mut rt, Pattern::Resize(Box::new(p))).unwrap();
    assert!(report.assertions > 1000, "{report:?}");
}

#[test]
fn a_desk_on_a_unit_grid_with_its_own_large_step_and_boxes_that_stay_put_passes() {
    let boxes = desk();
    let options = Options {
        step: 1.0,
        large_step: Some(16.0),
    };
    let mut rt = run(boxes.clone(), options, false);
    let p = pattern(&boxes, 1.0, 16.0, false);
    check_pattern(&mut rt, Pattern::Resize(Box::new(p))).unwrap();
}

#[test]
fn a_desk_whose_boxes_each_have_a_move_handle_passes() {
    let mut rt = moving_desk(true);
    let p = with_move_handles(pattern(&desk(), 4.0, 40.0, true));
    check_pattern(&mut rt, Pattern::Resize(Box::new(p))).unwrap();
}

#[test]
fn a_desk_without_move_handles_fails_a_check_that_expects_them() {
    let mut rt = moving_desk(false);
    let p = with_move_handles(pattern(&desk(), 4.0, 40.0, true));
    match check_pattern(&mut rt, Pattern::Resize(Box::new(p))) {
        Err(PatternError::Assertion { step, .. }) => {
            assert!(step.starts_with("start: each handle in Frame"), "{step}");
        }
        other => panic!("the desk passed: {other:?}"),
    }
}

#[test]
fn a_move_handle_on_a_box_that_isnt_movable_or_after_another_handle_fails_the_fixture() {
    let mut rt = moving_desk(true);
    let mut p = with_move_handles(pattern(&desk(), 4.0, 40.0, true));
    p.boxes[0].handles.swap(0, 1);
    let unmovable = with_move_handles(pattern(&desk(), 4.0, 40.0, false));
    for p in [p, unmovable] {
        match check_pattern(&mut rt, Pattern::Resize(Box::new(p))) {
            Err(PatternError::Assertion { step, .. }) => {
                assert!(step.contains("a Move handle only first"), "{step}");
            }
            other => panic!("the fixture passed: {other:?}"),
        }
    }
}

#[test]
fn a_desk_with_a_fourth_enabled_box_that_has_no_handles_passes() {
    let boxes = desk();
    let options = Options {
        step: 4.0,
        large_step: None,
    };
    let badge = Frame {
        name: "Badge",
        rect: Rect::new(380.0, 260.0, 60.0, 40.0),
        locked: false,
        limits: Limits {
            bounds: Some(Rect::new(330.0, 250.0, 150.0, 70.0)),
            ..Limits::default()
        },
    };
    let mut p = pattern(&boxes, 4.0, 40.0, true);
    let mut badge_box = pattern(&[badge], 4.0, 40.0, true).boxes.remove(0);
    badge_box.handles.clear();
    p.boxes.push(badge_box);
    let mut rt = run(boxes, options, true);
    rt.update(move |s, _| s.unhandled = Some(badge));
    rt.frame(FRAME);
    check_pattern(&mut rt, Pattern::Resize(Box::new(p))).unwrap();
}
