use rune::{Cx, El, Env, KeyEvent, Runtime, Tx, col, el, text};
use rune_ui_behaviors::testing::{ExpectedLassoItem, LassoPattern, Pattern, check_pattern};
use rune_ui_behaviors::{Lasso, LassoState, lens};
use ui_behaviors::{Item, Lasso as Model};

const FRAME: f64 = 1.0 / 60.0;
const SURFACE: (f32, f32) = (320.0, 208.0);

#[derive(Clone, Copy)]
struct Shape {
    name: &'static str,
    rect: [f32; 4],
    locked: bool,
}

impl Item for Shape {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.name
    }
    fn label(&self) -> &str {
        self.name
    }
}

const SHAPES: [Shape; 5] = [
    shape("Circle", 24.0, 24.0, 56.0, false),
    shape("Square", 134.0, 36.0, 56.0, false),
    shape("Dot", 70.0, 130.0, 56.0, false),
    shape("Tile", 206.0, 116.0, 56.0, false),
    shape("Star", 250.0, 20.0, 40.0, true),
];

const fn shape(name: &'static str, x: f32, y: f32, size: f32, locked: bool) -> Shape {
    Shape {
        name,
        rect: [x, y, size, size],
        locked,
    }
}

struct App {
    shapes: Vec<Shape>,
    lasso: LassoState<&'static str>,
    selected: Vec<&'static str>,
    refuse: bool,
}

fn locked(s: &App, key: &str) -> bool {
    s.shapes.iter().any(|t| t.name == key && t.locked)
}

fn swap(s: &mut App, tx: &mut Tx) {
    tx.instant();
    let last = s.shapes.len() - 1;
    let (first, end) = (s.shapes[0].rect, s.shapes[last].rect);
    s.shapes[0].rect = end;
    s.shapes[last].rect = first;
}

fn toggle(s: &mut App, key: &'static str) {
    match s.selected.iter().position(|k| *k == key) {
        Some(at) => {
            s.selected.remove(at);
        }
        None => s.selected.push(key),
    }
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let surface = Lasso::new("shapes", lens!(App => shapes, lasso))
        .item(|s: &App, item| {
            let key = *item.key;
            let shape = s.shapes.iter().find(|t| t.name == key).unwrap();
            let [x, y, w, h] = shape.rect;
            let look = el()
                .role("checkbox")
                .label(item.label.to_string())
                .checked(s.selected.contains(&key))
                .absolute(x, y)
                .size(w, h)
                .center()
                .child(text(item.label.to_string()));
            let look = match shape.locked {
                true => look.disabled(true),
                false => look
                    .focusable(true)
                    .on_press(move |s: &mut App| toggle(s, key)),
            };
            match item.touched {
                true => look.description("touched"),
                false => look,
            }
        })
        .selected(|s: &App| s.selected.clone())
        .selectable(|s: &App, key| !locked(s, key))
        .on_select(|s: &mut App, keys, _: &mut Tx| {
            if s.refuse {
                return false;
            }
            s.selected = keys;
            true
        })
        .view(s, cx, "Shapes")
        .size(SURFACE.0, SURFACE.1);
    col()
        .size(400.0, 320.0)
        .child(
            el().key("before")
                .size(40.0, 20.0)
                .label("before")
                .focusable(true)
                .on_key(|_: &mut App, _: &KeyEvent, _: &mut Tx| false),
        )
        .child(surface)
        .child(
            el().key("selection")
                .role("status")
                .label(s.selected.join(", ")),
        )
        .child(
            el().key("refuse")
                .size(40.0, 20.0)
                .label("Refuse selections")
                .on_press(|s: &mut App| s.refuse = !s.refuse),
        )
        .child(
            el().key("swap")
                .size(40.0, 20.0)
                .label("Swap the first and the last shape")
                .on_press_tx(swap),
        )
}

fn run(shapes: &[Shape]) -> Runtime<App> {
    let app = App {
        shapes: shapes.to_vec(),
        lasso: LassoState::new(Model::new()),
        selected: Vec::new(),
        refuse: false,
    };
    let mut rt = Runtime::new(app, view, (400.0, 320.0), Env::default());
    rt.frame(FRAME);
    rt
}

fn pattern(shapes: &[Shape]) -> LassoPattern {
    LassoPattern {
        surface_key: "shapes".into(),
        name: "Shapes".into(),
        before_key: "before".into(),
        items: (shapes.iter())
            .map(|t| ExpectedLassoItem {
                key: format!("shapes/row/{}", t.name),
                name: t.name.into(),
                rect: t.rect.map(f64::from),
                selectable: !t.locked,
            })
            .collect(),
        rectangle_key: "shapes/lasso".into(),
        touched_description: "touched".into(),
        selection_key: "selection".into(),
        refuse_key: "refuse".into(),
        swap_key: "swap".into(),
    }
}

#[test]
fn vercel_s_shapes_and_a_locked_star_pass() {
    let mut rt = run(&SHAPES);
    let report = check_pattern(&mut rt, Pattern::Lasso(Box::new(pattern(&SHAPES)))).unwrap();
    assert!(report.assertions > 500, "{report:?}");
}

#[test]
fn a_locked_shape_among_the_others_passes() {
    let shapes = [
        SHAPES[0],
        SHAPES[1],
        Shape {
            locked: true,
            ..SHAPES[2]
        },
        SHAPES[3],
    ];
    let mut rt = run(&shapes);
    check_pattern(&mut rt, Pattern::Lasso(Box::new(pattern(&shapes)))).unwrap();
}

#[test]
fn a_fixture_without_a_locked_item_is_refused() {
    let shapes = &SHAPES[..4];
    let mut rt = run(shapes);
    let err = check_pattern(&mut rt, Pattern::Lasso(Box::new(pattern(shapes)))).unwrap_err();
    assert!(format!("{err:?}").contains("fixture"), "{err:?}");
}
