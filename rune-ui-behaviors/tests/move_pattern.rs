use rune::{Cx, El, Env, KeyEvent, Runtime, Tx, col, el};
use rune_ui_behaviors::testing::{ExpectedMoveItem, MovePattern, Pattern, check_pattern};
use rune_ui_behaviors::{Move, lens};
use ui_behaviors::moving::{Bounds, Options, Piece};
use ui_behaviors::{Item, Move as Model, Point};

const FRAME: f64 = 1.0 / 60.0;
const SIZE: f64 = 40.0;
const BOARD: (f64, f64) = (256.0, 160.0);
const BOUNDS: Bounds = Bounds {
    min_x: 0.0,
    min_y: 0.0,
    max_x: BOARD.0 - SIZE,
    max_y: BOARD.1 - SIZE,
};
const GROUP: &[&str] = &["Lemon", "Rocket", "Moon"];
const ZOOM: f64 = 0.5;

#[derive(Clone, Copy)]
struct Sticker {
    name: &'static str,
    at: Point,
    pinned: bool,
    bounds: Bounds,
}

impl Item for Sticker {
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

impl Piece for Sticker {
    fn position(&self) -> Point {
        self.at
    }
    fn bounds(&self) -> Option<Bounds> {
        Some(self.bounds)
    }
}

fn sticker(name: &'static str, x: f64, y: f64, pinned: bool) -> Sticker {
    Sticker {
        name,
        at: Point::new(x, y),
        pinned,
        bounds: BOUNDS,
    }
}

struct App {
    stickers: Vec<Sticker>,
    moving: Model<&'static str>,
    group: &'static [&'static str],
    refuse: bool,
    zoom: f64,
    inset: f32,
}

fn stop(key: &'static str) -> El {
    el().key(key)
        .size(40.0, 20.0)
        .label(key)
        .focusable(true)
        .on_key(|_: &mut App, _: &KeyEvent, _: &mut Tx| false)
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let board = Move::new("stickers", lens!(App => stickers, moving))
        .item(|_, _| el().size(SIZE as f32, SIZE as f32))
        .group(|s: &App, key| match s.group.contains(key) {
            true => s.group.to_vec(),
            false => vec![*key],
        })
        .scale(|s: &App| s.zoom)
        .on_move(|s: &mut App, moved, _, _: &mut Tx| {
            if s.refuse {
                return false;
            }
            for (key, to) in moved {
                s.stickers.iter_mut().find(|t| t.name == key).unwrap().at = to;
            }
            true
        })
        .view(s, cx, "Stickers")
        .size(BOARD.0 as f32, BOARD.1 as f32)
        .scale(s.zoom as f32)
        .origin(0.0, 0.0);
    let held: Vec<String> = (s.stickers.iter())
        .map(|t| format!("{} {}, {}", t.name, t.at.x, t.at.y))
        .collect();
    col()
        .size(600.0, 400.0)
        .child(stop("before"))
        .child(
            el().w(BOARD.0 as f32 + s.inset)
                .h(BOARD.1 as f32)
                .child(board.absolute(s.inset, 0.0)),
        )
        .child(stop("after"))
        .child(el().key("positions").role("status").label(held.join("; ")))
        .child(
            el().key("refuse")
                .size(40.0, 20.0)
                .label("Refuse moves")
                .on_press(|s: &mut App| s.refuse = !s.refuse),
        )
        .child(el().key("zoom").size(40.0, 20.0).label("Zoom").on_press_tx(
            |s: &mut App, tx: &mut Tx| {
                tx.instant();
                s.zoom = if s.zoom == 1.0 { ZOOM } else { 1.0 };
            },
        ))
}

fn run(stickers: Vec<Sticker>, options: Options, group: &'static [&'static str]) -> Runtime<App> {
    let app = App {
        stickers,
        moving: Model::new(options),
        group,
        refuse: false,
        zoom: 1.0,
        inset: 0.0,
    };
    let mut rt = Runtime::new(app, view, (600.0, 400.0), Env::default());
    rt.frame(FRAME);
    rt
}

fn pattern(stickers: &[Sticker], step: f64, large_step: f64, group: &[&str]) -> MovePattern {
    MovePattern {
        board_key: "stickers".into(),
        name: "Stickers".into(),
        before_key: "before".into(),
        after_key: "after".into(),
        items: (stickers.iter())
            .map(|t| ExpectedMoveItem {
                key: format!("stickers/row/{}", t.name),
                name: t.name.into(),
                position: (t.at.x, t.at.y),
                size: (SIZE, SIZE),
                enabled: !t.pinned,
            })
            .collect(),
        step,
        large_step,
        bounds: {
            let b = stickers[0].bounds;
            [b.min_x, b.min_y, b.max_x, b.max_y]
        },
        group: group.iter().map(|&g| g.to_owned()).collect(),
        positions_key: "positions".into(),
        refuse_key: "refuse".into(),
        zoom_key: "zoom".into(),
        zoom: ZOOM,
    }
}

#[test]
fn a_board_of_stickers_passes() {
    let stickers = vec![
        sticker("Cactus", 24.0, 28.0, false),
        sticker("Lemon", 108.0, 96.0, false),
        sticker("Rocket", 192.0, 20.0, false),
        sticker("Moon", 60.0, 100.0, true),
    ];
    let mut rt = run(
        stickers.clone(),
        Options {
            step: 4.0,
            large_step: None,
        },
        GROUP,
    );
    let p = pattern(&stickers, 4.0, 40.0, GROUP);
    let report = check_pattern(&mut rt, Pattern::Move(Box::new(p))).unwrap();
    assert!(report.assertions > 500, "{report:?}");
}

#[test]
fn a_board_on_a_half_unit_grid_with_its_own_large_step_passes() {
    let stickers = vec![
        sticker("Cactus", 4.5, 8.0, false),
        sticker("Moon", 150.0, 60.5, true),
        sticker("Lemon", 100.5, 70.0, false),
        sticker("Rocket", 30.0, 90.5, false),
    ];
    let mut rt = run(
        stickers.clone(),
        Options {
            step: 0.5,
            large_step: Some(16.0),
        },
        GROUP,
    );
    let p = pattern(&stickers, 0.5, 16.0, GROUP);
    check_pattern(&mut rt, Pattern::Move(Box::new(p))).unwrap();
}

#[test]
fn a_group_that_lists_an_item_twice_passes() {
    const TWICE: &[&str] = &["Lemon", "Rocket", "Lemon", "Moon"];
    let stickers = vec![
        sticker("Cactus", 24.0, 28.0, false),
        sticker("Lemon", 108.0, 96.0, false),
        sticker("Rocket", 192.0, 20.0, false),
        sticker("Moon", 60.0, 100.0, true),
    ];
    let options = Options {
        step: 4.0,
        large_step: None,
    };
    let mut rt = run(stickers.clone(), options, TWICE);
    let p = pattern(&stickers, 4.0, 40.0, TWICE);
    check_pattern(&mut rt, Pattern::Move(Box::new(p))).unwrap();
}

#[test]
fn a_board_whose_bounds_end_at_minus_zero_passes() {
    let bounds = Bounds {
        min_x: -216.0,
        max_x: -0.0,
        ..BOUNDS
    };
    let stickers: Vec<Sticker> = [
        sticker("Cactus", -2.0, 28.0, false),
        sticker("Lemon", -148.0, 96.0, false),
        sticker("Rocket", -64.0, 20.0, false),
        sticker("Moon", -196.0, 100.0, true),
    ]
    .map(|t| Sticker { bounds, ..t })
    .into();
    let options = Options {
        step: 4.0,
        large_step: None,
    };
    let mut rt = run(stickers.clone(), options, GROUP);
    rt.update(|s, tx| {
        tx.instant();
        s.inset = 235.0;
    });
    rt.frame(FRAME);
    let p = pattern(&stickers, 4.0, 40.0, GROUP);
    check_pattern(&mut rt, Pattern::Move(Box::new(p))).unwrap();
}
