use rune::{Cx, El, Env, KeyEvent, Runtime, Tx, col, el, row, text};
use rune_ui_behaviors::testing::{
    ExpectedOrientation, ExpectedReorderItem, Pattern, ReorderPattern, check_pattern,
};
use rune_ui_behaviors::{Reorder, ReorderState, lens};
use ui_behaviors::reorder::Layout;
use ui_behaviors::{Item, LayoutDirection, Reorder as Model};

const FRAME: f64 = 1.0 / 60.0;

#[derive(Clone, Copy)]
struct Fruit {
    name: &'static str,
    enabled: bool,
}

const FRUIT: [Fruit; 4] = [
    Fruit {
        name: "Apple",
        enabled: true,
    },
    Fruit {
        name: "Banana",
        enabled: true,
    },
    Fruit {
        name: "Cherry",
        enabled: false,
    },
    Fruit {
        name: "Date",
        enabled: true,
    },
];

impl Item for Fruit {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.name
    }
    fn label(&self) -> &str {
        self.name
    }
    fn disabled(&self) -> bool {
        !self.enabled
    }
}

struct App {
    fruit: Vec<Fruit>,
    reorder: ReorderState<&'static str>,
    dir: LayoutDirection,
    whole_item: bool,
    refuse: bool,
}

fn list(whole_item: bool) -> Reorder<App, Vec<Fruit>> {
    let list = Reorder::new("fruit", lens!(App => fruit, reorder))
        .item(|_, item, handle| {
            row()
                .size(120.0, 30.0)
                .child(handle)
                .child(text(item.label.to_string()))
        })
        .on_reorder(|s: &mut App, order, _, _: &mut Tx| {
            if s.refuse {
                return false;
            }
            s.fruit
                .sort_by_key(|f| order.iter().position(|k| *k == f.name));
            true
        });
    match whole_item {
        true => list.drag_whole_item(),
        false => list,
    }
}

fn stop(key: &'static str) -> El {
    el().key(key)
        .size(40.0, 20.0)
        .label(key)
        .focusable(true)
        .on_key(|_: &mut App, _: &KeyEvent, _: &mut Tx| false)
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let order: Vec<&str> = s.fruit.iter().map(|f| f.name).collect();
    col()
        .size(600.0, 400.0)
        .child(stop("before"))
        .child(list(s.whole_item).view(s, cx, "Fruit", s.dir))
        .child(stop("after"))
        .child(el().key("order").role("status").label(order.join(", ")))
        .child(
            el().key("refuse")
                .size(40.0, 20.0)
                .label("Refuse drops")
                .on_press(|s: &mut App| s.refuse = !s.refuse),
        )
}

fn run(layout: Layout, dir: LayoutDirection, whole_item: bool) -> Runtime<App> {
    let app = App {
        fruit: FRUIT.into(),
        reorder: ReorderState::new(Model::new(layout)),
        dir,
        whole_item,
        refuse: false,
    };
    let mut rt = Runtime::new(app, view, (600.0, 400.0), Env::default());
    rt.frame(FRAME);
    rt
}

fn pattern(orientation: ExpectedOrientation, rtl: bool, whole_item: bool) -> ReorderPattern {
    ReorderPattern {
        list_key: "fruit".into(),
        name: "Fruit".into(),
        before_key: "before".into(),
        after_key: "after".into(),
        items: FRUIT
            .iter()
            .map(|fruit| ExpectedReorderItem {
                key: format!("fruit/row/{}", fruit.name),
                name: fruit.name.into(),
                handle_key: format!("fruit/handle/{}", fruit.name),
                handle_name: format!("Reorder {}", fruit.name),
                enabled: fruit.enabled,
            })
            .collect(),
        orientation,
        rtl,
        order_key: "order".into(),
        refuse_key: "refuse".into(),
        preview_key: "fruit/preview".into(),
        whole_item,
    }
}

#[test]
fn a_vertical_list_by_its_handles_passes() {
    let mut rt = run(Layout::Vertical, LayoutDirection::LeftToRight, false);
    let p = pattern(ExpectedOrientation::Vertical, false, false);
    let report = check_pattern(&mut rt, Pattern::Reorder(Box::new(p))).unwrap();
    assert!(report.assertions > 300, "{report:?}");
}

#[test]
fn a_horizontal_list_right_to_left_passes() {
    let mut rt = run(Layout::Horizontal, LayoutDirection::RightToLeft, false);
    let p = pattern(ExpectedOrientation::Horizontal, true, false);
    check_pattern(&mut rt, Pattern::Reorder(Box::new(p))).unwrap();
}

#[test]
fn a_list_whose_whole_items_drag_passes() {
    let mut rt = run(Layout::Vertical, LayoutDirection::LeftToRight, true);
    let p = pattern(ExpectedOrientation::Vertical, false, true);
    check_pattern(&mut rt, Pattern::Reorder(Box::new(p))).unwrap();
}
