use std::borrow::Cow;

use rune::{Cx, El, Env, KeyEvent, Runtime, Tx, col, el, row, text};
use rune_ui_behaviors::testing::{
    ExpectedList, ExpectedTransferItem, Pattern, PatternError, TransferPattern, check_pattern,
};
use rune_ui_behaviors::{Transfer, TransferState, lens};
use ui_behaviors::reorder::MessageKind;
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

/// What the fixture gets wrong, for the check to catch.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Mistake {
    /// The app moves each item alone, the selection ignored.
    NoGroup,
    /// The app's words name the item picked up, whatever moves with it.
    CountLeftOut,
    /// A checkbox never reads as checked.
    NeverChecked,
    /// The checkboxes take no focus.
    BoxesOffTabs,
    /// The app moves only the item picked up when the block drops.
    OnlyThePickedUpOneMoves,
    /// A drag moves the item alone, the selection ignored.
    PointerMovesOne,
    /// Any pickup moves the selection, the item picked up outside it too.
    SelectionOnAnyPickup,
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
    /// Each item has a checkbox that selects it.
    boxes: bool,
    selected: Vec<Name>,
    mistake: Option<Mistake>,
}

fn select(s: &mut App, name: Name) {
    match s.selected.iter().position(|&n| n == name) {
        Some(at) => {
            s.selected.remove(at);
        }
        None => s.selected.push(name),
    }
}

fn checkbox(s: &App, name: Name) -> El {
    let checked = s.selected.contains(&name) && s.mistake != Some(Mistake::NeverChecked);
    el().key(format!("select/{name}"))
        .size(16.0, 16.0)
        .role("checkbox")
        .label(format!("Select {name}"))
        .checked(checked)
        .focusable(s.mistake != Some(Mistake::BoxesOffTabs))
        .on_press(move |s: &mut App| select(s, name))
}

fn packing(s: &App) -> Transfer<App, Packing> {
    let transfer = Transfer::new("packing", lens!(App => packing, transfer))
        .item(|s, item, handle| {
            let look = row().size(100.0, 30.0);
            let look = match s.boxes && !item.preview {
                true => look.child(checkbox(s, item.key)),
                false => look,
            };
            look.child(handle).child(text(item.label.to_string()))
        })
        .list(|_, _, list| col().padding(10.0).child(list.size(100.0, 240.0)))
        .on_transfer(|s: &mut App, mut change, _: &mut Tx| {
            if s.refuse {
                return false;
            }
            if s.mistake == Some(Mistake::OnlyThePickedUpOneMoves) {
                let others: Vec<Name> = (change.moved.iter())
                    .filter(|(name, _)| *name != change.key)
                    .map(|(name, _)| *name)
                    .collect();
                for (_, names) in &mut change.lists {
                    names.retain(|name| !others.contains(name));
                }
                for (name, from) in &change.moved {
                    if *name != change.key {
                        let at = change.lists.iter().position(|(l, _)| l == from).unwrap();
                        change.lists[at].1.push(*name);
                    }
                }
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
        });
    let transfer = match s.mistake {
        Some(Mistake::NoGroup) => transfer,
        Some(Mistake::PointerMovesOne) => transfer.group(|s: &App, key| {
            let dragged = s.transfer.model().drag_id().is_some();
            match !dragged && s.selected.contains(key) {
                true => s.selected.clone(),
                false => Vec::new(),
            }
        }),
        Some(Mistake::SelectionOnAnyPickup) => transfer.group(|s: &App, _| s.selected.clone()),
        _ => transfer.group(|s: &App, key| match s.selected.contains(key) {
            true => s.selected.clone(),
            false => Vec::new(),
        }),
    };
    match s.mistake {
        Some(Mistake::CountLeftOut) => transfer.message(|_, message, label, list| {
            let at = format!("{list}, position {} of {}", message.position, message.total);
            match message.kind {
                MessageKind::Grab => format!("Picked up {label}, {at}."),
                MessageKind::Move => format!("{label}, {at}."),
                MessageKind::Drop => format!("Dropped {label} in {at}."),
                MessageKind::Cancel => format!("Moved {label} back to {at}."),
            }
        }),
        _ => transfer,
    }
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
        .child(packing(s).view(s, cx, s.dir))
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
    run_with(dir, false, None)
}

fn run_with(dir: LayoutDirection, boxes: bool, mistake: Option<Mistake>) -> Runtime<App> {
    run_selecting(dir, boxes, mistake, Vec::new())
}

fn run_selecting(
    dir: LayoutDirection,
    boxes: bool,
    mistake: Option<Mistake>,
    selected: Vec<Name>,
) -> Runtime<App> {
    let app = App {
        packing: Packing(places()),
        transfer: TransferState::default(),
        dir,
        refuse: false,
        boxes,
        selected,
        mistake,
    };
    let mut rt = Runtime::new(app, view, (600.0, 400.0), Env::default());
    rt.frame(FRAME);
    rt
}

fn pattern(rtl: bool) -> TransferPattern {
    pattern_with(rtl, false)
}

fn pattern_with(rtl: bool, boxes: bool) -> TransferPattern {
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
                        select_key: boxes.then(|| format!("select/{}", thing.name)),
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

fn check_boxes(rtl: bool, mistake: Option<Mistake>) -> Result<usize, PatternError> {
    let dir = match rtl {
        false => LayoutDirection::LeftToRight,
        true => LayoutDirection::RightToLeft,
    };
    let mut rt = run_with(dir, true, mistake);
    let pattern = Pattern::Transfer(Box::new(pattern_with(rtl, true)));
    check_pattern(&mut rt, pattern).map(|report| report.assertions)
}

#[test]
fn packing_lists_with_checkboxes_move_the_selection_as_one_block() {
    let left_to_right = check_boxes(false, None).unwrap();
    assert!(left_to_right > 2000, "{left_to_right} assertions");
    check_boxes(true, None).unwrap();
}

#[test]
fn each_mistake_with_the_selection_fails_where_a_user_would_meet_it() {
    let mistakes = [
        Mistake::NoGroup,
        Mistake::CountLeftOut,
        Mistake::NeverChecked,
        Mistake::BoxesOffTabs,
        Mistake::OnlyThePickedUpOneMoves,
        Mistake::PointerMovesOne,
        Mistake::SelectionOnAnyPickup,
    ];
    let failed: Vec<(Mistake, String)> = (mistakes.into_iter())
        .map(|mistake| match check_boxes(false, Some(mistake)) {
            Err(PatternError::Assertion { step, .. }) => (mistake, step),
            other => panic!("{mistake:?} passed the check: {other:?}"),
        })
        .collect();
    let gather = "Space gathers the selection from every list into one block";
    let shown = "Closet's items in the order shown, with their places";
    // Where each fails: how its step starts, and how what it asserted ends.
    let expected = [
        (Mistake::NoGroup, gather, shown),
        (Mistake::CountLeftOut, gather, "what a reader hears"),
        (
            Mistake::NeverChecked,
            "Space selects ",
            "'s checkbox inside it, checked",
        ),
        (
            Mistake::BoxesOffTabs,
            "Tab onto Jacket's checkbox",
            "focus and its ring",
        ),
        (
            Mistake::OnlyThePickedUpOneMoves,
            "Space drops the block in the last list",
            shown,
        ),
        (
            Mistake::PointerMovesOne,
            "drag the selection into the first list, below its last item's middle",
            "",
        ),
        (
            Mistake::SelectionOnAnyPickup,
            "Space picks up an unselected item alone, while two others are selected",
            "",
        ),
    ];
    let matched = failed.len() == expected.len()
        && (failed.iter().zip(&expected)).all(|((m, step), (e, starts, ends))| {
            m == e && step.starts_with(starts) && step.ends_with(ends)
        });
    assert!(matched, "{failed:#?}");
}

#[test]
fn a_board_with_a_card_checked_at_the_start_fails_the_fixture_check() {
    let mut rt = run_selecting(LayoutDirection::LeftToRight, true, None, vec!["Boots"]);
    let failed = check_pattern(
        &mut rt,
        Pattern::Transfer(Box::new(pattern_with(false, true))),
    );
    let Err(PatternError::Assertion { step, observed, .. }) = failed else {
        panic!("{failed:?}");
    };
    assert_eq!(
        step,
        "fixture: every checkbox unchecked at the start, as the check starts with no selection"
    );
    assert_eq!(observed, "1");
}
