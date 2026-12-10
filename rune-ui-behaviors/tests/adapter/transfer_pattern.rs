use std::borrow::Cow;

use rune::{Cx, El, Env, KeyEvent, Runtime, Tx, col, el, row, text};
use rune_ui_behaviors::testing::{
    ExpectedList, ExpectedTransferItem, Pattern, TransferPattern, check_pattern,
};
use rune_ui_behaviors::{Transfer, TransferState, lens};
use ui_behaviors::transfer::Lists;
use ui_behaviors::{Item, LayoutDirection};

const FRAME: f64 = 1.0 / 60.0;

type Name = &'static str;

#[derive(Clone, Copy)]
struct Thing {
    name: Name,
    enabled: bool,
}

impl Item for Thing {
    type Key = Name;
    fn key(&self) -> Name {
        self.name
    }
    fn label(&self) -> &str {
        self.name
    }
    fn disabled(&self) -> bool {
        !self.enabled
    }
}

struct Place {
    name: Name,
    most: Option<usize>,
    things: Vec<Thing>,
}

struct Packing(Vec<Place>);

impl Lists for Packing {
    type List = Name;
    type Items = Vec<Thing>;
    fn len(&self) -> usize {
        self.0.len()
    }
    fn list(&self, index: usize) -> Name {
        self.0[index].name
    }
    fn items(&self, index: usize) -> &Vec<Thing> {
        &self.0[index].things
    }
    fn label(&self, index: usize) -> Cow<'_, str> {
        Cow::Borrowed(self.0[index].name)
    }
    fn accepts(&self, item: &Name, list: &Name) -> bool {
        let place = self.0.iter().find(|p| p.name == *list).unwrap();
        let others = place.things.iter().filter(|t| t.name != *item).count();
        place.most.is_none_or(|most| others < most)
    }
}

fn thing(name: Name, enabled: bool) -> Thing {
    Thing { name, enabled }
}

fn places() -> Vec<Place> {
    vec![
        Place {
            name: "Closet",
            most: None,
            things: vec![
                thing("Jacket", true),
                thing("Boots", true),
                thing("Scarf", true),
                thing("Gloves", false),
            ],
        },
        Place {
            name: "Bag",
            most: Some(2),
            things: vec![thing("Passport", true)],
        },
        Place {
            name: "Box",
            most: None,
            things: Vec::new(),
        },
    ]
}

struct App {
    packing: Packing,
    transfer: TransferState<Name, Name>,
    dir: LayoutDirection,
    refuse: bool,
}

fn packing() -> Transfer<App, Packing> {
    Transfer::new("packing", lens!(App => packing, transfer))
        .item(|_, item, handle| {
            row()
                .size(100.0, 30.0)
                .child(handle)
                .child(text(item.label.to_string()))
        })
        .list(|_, _, list| col().padding(10.0).child(list.size(100.0, 240.0)))
        .on_transfer(|s: &mut App, change, _: &mut Tx| {
            if s.refuse {
                return false;
            }
            let mut things: Vec<Thing> = (s.packing.0.iter_mut())
                .flat_map(|p| std::mem::take(&mut p.things))
                .collect();
            for (place, (_, names)) in s.packing.0.iter_mut().zip(&change.lists) {
                for name in names {
                    let at = things.iter().position(|t| t.name == *name).unwrap();
                    place.things.push(things.remove(at));
                }
            }
            true
        })
}

fn stop(key: &'static str) -> El {
    el().key(key)
        .size(40.0, 20.0)
        .label(key)
        .focusable(true)
        .on_key(|_: &mut App, _: &KeyEvent, _: &mut Tx| false)
}

fn held(s: &App) -> String {
    let lists: Vec<String> = (s.packing.0.iter())
        .map(|p| {
            let names: Vec<&str> = p.things.iter().map(|t| t.name).collect();
            format!("{}: {}", p.name, names.join(", "))
        })
        .collect();
    lists.join("; ")
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    col()
        .size(600.0, 400.0)
        .child(stop("before"))
        .child(packing().view(s, cx, s.dir))
        .child(stop("after"))
        .child(el().key("lists").role("status").label(held(s)))
        .child(
            el().key("refuse")
                .size(40.0, 20.0)
                .label("Refuse drops")
                .on_press(|s: &mut App| s.refuse = !s.refuse),
        )
}

fn run(dir: LayoutDirection) -> Runtime<App> {
    let app = App {
        packing: Packing(places()),
        transfer: TransferState::default(),
        dir,
        refuse: false,
    };
    let mut rt = Runtime::new(app, view, (600.0, 400.0), Env::default());
    rt.frame(FRAME);
    rt
}

fn pattern(rtl: bool) -> TransferPattern {
    TransferPattern {
        board_key: "packing".into(),
        lists: places()
            .into_iter()
            .map(|place| ExpectedList {
                name: place.name.into(),
                most: place.most,
                items: (place.things.iter())
                    .map(|thing| ExpectedTransferItem {
                        key: format!("packing/row/{}", thing.name),
                        name: thing.name.into(),
                        handle_key: format!("packing/handle/{}", thing.name),
                        handle_name: format!("Move {}", thing.name),
                        enabled: thing.enabled,
                    })
                    .collect(),
            })
            .collect(),
        before_key: "before".into(),
        after_key: "after".into(),
        rtl,
        lists_key: "lists".into(),
        refuse_key: "refuse".into(),
        preview_key: "packing/preview".into(),
    }
}

#[test]
fn packing_lists_left_to_right_pass() {
    let mut rt = run(LayoutDirection::LeftToRight);
    let report = check_pattern(&mut rt, Pattern::Transfer(Box::new(pattern(false)))).unwrap();
    assert!(report.assertions > 1500, "{report:?}");
}

#[test]
fn packing_lists_right_to_left_pass() {
    let mut rt = run(LayoutDirection::RightToLeft);
    check_pattern(&mut rt, Pattern::Transfer(Box::new(pattern(true)))).unwrap();
}
