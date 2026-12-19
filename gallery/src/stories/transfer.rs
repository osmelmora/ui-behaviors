use std::borrow::Cow;

use rune::{Cx, Direction, El, Tx, col, el, row, text};
use rune_ui_behaviors::testing::{ExpectedList, ExpectedTransferItem, Pattern, TransferPattern};
use rune_ui_behaviors::{Transfer, TransferItemView, TransferState, lens};
use ui_behaviors::transfer::Lists;
use ui_behaviors::{Item, LayoutDirection};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

type Name = &'static str;

#[derive(Clone, Copy)]
pub struct Card {
    name: Name,
    tag: &'static str,
    blocked: bool,
}

impl Item for Card {
    type Key = Name;
    fn key(&self) -> Name {
        self.name
    }
    fn label(&self) -> &str {
        self.name
    }
    fn disabled(&self) -> bool {
        self.blocked
    }
}

pub struct Column {
    id: Name,
    name: &'static str,
    most: Option<usize>,
    cards: Vec<Card>,
}

pub struct Columns(Vec<Column>);

impl Lists for Columns {
    type List = Name;
    type Items = Vec<Card>;
    fn len(&self) -> usize {
        self.0.len()
    }
    fn list(&self, index: usize) -> Name {
        self.0[index].id
    }
    fn items(&self, index: usize) -> &Vec<Card> {
        &self.0[index].cards
    }
    fn label(&self, index: usize) -> Cow<'_, str> {
        Cow::Borrowed(self.0[index].name)
    }
    fn accepts(&self, item: &Name, list: &Name) -> bool {
        let Some(column) = self.0.iter().find(|c| c.id == *list) else {
            return false;
        };
        let others = column.cards.iter().filter(|c| c.name != *item).count();
        column.most.is_none_or(|most| others < most)
    }
}

pub struct TransferStory {
    columns: Columns,
    state: TransferState<Name, Name>,
    dir: LayoutDirection,
    refuse: bool,
    /// Each card has a checkbox, and the cards checked move together.
    boxes: bool,
    selected: Vec<Name>,
    slot: Slot,
}

staged!(TransferStory);

const fn card(name: Name, tag: &'static str, blocked: bool) -> Card {
    Card { name, tag, blocked }
}

fn columns() -> Vec<Column> {
    vec![
        Column {
            id: "todo",
            name: "To do",
            most: None,
            cards: vec![
                card("Search", "Feature", false),
                card("Billing", "Blocked", true),
                card("Login", "Bug", false),
                card("Icons", "Design", false),
            ],
        },
        Column {
            id: "doing",
            name: "Doing",
            most: Some(2),
            cards: vec![card("Docs", "Chore", false)],
        },
        Column {
            id: "done",
            name: "Done",
            most: None,
            cards: Vec::new(),
        },
    ]
}

fn init() -> TransferStory {
    TransferStory {
        columns: Columns(columns()),
        state: TransferState::default(),
        dir: LayoutDirection::LeftToRight,
        refuse: false,
        boxes: false,
        selected: Vec::new(),
        slot: Slot::default(),
    }
}

fn grip(p: Pal) -> El {
    let bar = || el().w(10.0).h(2.0).radius(1.0).fill(p.muted);
    col()
        .size(22.0, 22.0)
        .gap(2.0)
        .center()
        .radius(look::RADIUS - 2.0)
        .hover(p.hover)
        .press(p.press)
        .focus_ring(2.0, 0.0, p.accent)
        .children([bar(), bar(), bar()])
}

fn select(s: &mut TransferStory, name: Name) {
    match s.selected.iter().position(|&n| n == name) {
        Some(at) => {
            s.selected.remove(at);
        }
        None => s.selected.push(name),
    }
}

fn checkbox(p: Pal, s: &TransferStory, name: Name) -> El {
    let checked = s.selected.contains(&name);
    let mark = (checked).then(|| el().size(8.0, 8.0).radius(2.0).fill(p.surface));
    col()
        .key(format!("select/{name}"))
        .size(16.0, 16.0)
        .center()
        .radius(4.0)
        .fill(if checked { p.accent } else { p.surface })
        .outline(1.0, 0.0, if checked { p.accent } else { p.line })
        .focus_ring(2.0, 2.0, p.accent)
        .role("checkbox")
        .label(format!("Select {name}"))
        .checked(checked)
        .focusable(true)
        .on_press(move |s: &mut TransferStory| select(s, name))
        .children(mark)
}

fn look(p: Pal, card: &TransferItemView<'_, Name, Name>, tag: &str, handle: El) -> El {
    let ink = if card.disabled { p.faint } else { p.text };
    let fill = match (card.preview, card.moving) {
        (false, true) => p.accent_soft,
        _ => p.surface,
    };
    let body = row()
        .w(168.0)
        .h(look::CONTROL + 6.0)
        .px(6.0)
        .gap(8.0)
        .center_y()
        .radius(look::RADIUS)
        .fill(fill)
        .outline(1.0, 0.0, if card.preview { p.accent } else { p.line })
        .child(handle)
        .child(text(card.label.to_string()).font(look::BODY).color(ink))
        .child(el().grow(1.0))
        .child(text(tag.to_owned()).font(look::SMALL).color(p.muted));
    let body = match (card.preview, card.count) {
        (true, 2..) => body.child(
            text(format!("{}", card.count))
                .font(look::SMALL_STRONG)
                .color(p.accent),
        ),
        _ => body,
    };
    match card.dragging {
        true => body.opacity(0.5),
        false => body,
    }
}

fn tag_of(s: &TransferStory, name: Name) -> &'static str {
    (s.columns.0.iter().flat_map(|c| &c.cards))
        .find(|c| c.name == name)
        .map_or("", |c| c.tag)
}

fn board(p: Pal) -> Transfer<TransferStory, Columns> {
    Transfer::new("board", lens!(TransferStory => columns, state))
        .item(move |s, card, handle| {
            let handle = match s.boxes && !card.preview {
                true => row()
                    .gap(6.0)
                    .center_y()
                    .child(checkbox(p, s, card.key))
                    .child(handle),
                false => handle,
            };
            look(p, card, tag_of(s, card.key), handle)
        })
        .group(|s: &TransferStory, card| match s.selected.contains(card) {
            true => s.selected.clone(),
            false => Vec::new(),
        })
        .handle(move |_, _| grip(p))
        .list(move |s: &TransferStory, list, element| {
            let most = (s.columns.0.iter())
                .find(|c| c.id == *list.key)
                .and_then(|c| c.most);
            let heading = row()
                .gap(6.0)
                .center_y()
                .child(
                    text(list.label.to_string())
                        .font(look::STRONG)
                        .color(p.text),
                )
                .children(
                    most.map(|most| text(format!("Max {most}")).font(look::SMALL).color(p.muted)),
                );
            col().px(8.0).gap(8.0).child(heading).child(
                element
                    .w(184.0)
                    .h(220.0)
                    .padding(8.0)
                    .gap(4.0)
                    .radius(look::RADIUS)
                    .fill(p.sunken),
            )
        })
        .on_transfer(|s: &mut TransferStory, change, _: &mut Tx| {
            // A list is asked about one card at a time, so a group can overfill one.
            let overfills = (s.columns.0.iter().zip(&change.lists))
                .any(|(c, (_, names))| c.most.is_some_and(|most| names.len() > most));
            if s.refuse || overfills {
                return false;
            }
            let mut cards: Vec<Card> = (s.columns.0.iter_mut())
                .flat_map(|c| std::mem::take(&mut c.cards))
                .collect();
            for (column, (_, names)) in s.columns.0.iter_mut().zip(&change.lists) {
                for name in names {
                    if let Some(at) = cards.iter().position(|c| c.name == *name) {
                        column.cards.push(cards.remove(at));
                    }
                }
            }
            true
        })
}

fn held(s: &TransferStory) -> String {
    let columns: Vec<String> = (s.columns.0.iter())
        .map(|c| {
            let names: Vec<&str> = c.cards.iter().map(|card| card.name).collect();
            format!("{}: {}", c.name, names.join(", "))
        })
        .collect();
    columns.join("; ")
}

fn view(s: &TransferStory, cx: &mut Cx<TransferStory>) -> El {
    let p = look::pal(cx);
    let dir = match s.dir {
        LayoutDirection::LeftToRight => Direction::Ltr,
        LayoutDirection::RightToLeft => Direction::Rtl,
    };
    let held = held(s);
    let refuse = match s.refuse {
        true => "Take drops",
        false => "Refuse drops",
    };
    let refuse = look::button(p, refuse)
        .key("refuse")
        .role("button")
        .label(refuse)
        .on_press(|s: &mut TransferStory| s.refuse = !s.refuse);
    look::page(
        p,
        "Transfer",
        "Each card's handle picks it up with Space or Enter. Up, Down, Home and End move it in its \
         column, Left and Right to the next column that takes it, Space or Enter drops it, and \
         Escape puts it back. Drag a handle to move a card. Doing holds two cards at most, and \
         Billing is blocked. With checkboxes, the cards checked move with the one picked up, and \
         Doing refuses a drop that would hold more than two.",
    )
    .dir(dir)
    .child(row().child(look::stop::<TransferStory>(p, "before", "Before")))
    .child(row().child(board(p).view(s, cx, s.dir)))
    .child(row().child(look::stop::<TransferStory>(p, "after", "After")))
    .child(row().child(refuse))
    .child(
        look::readouts().child(
            row()
                .gap(4.0)
                .center_y()
                .child(text("Columns").font(look::SMALL).color(p.muted))
                .child(
                    el().key("columns")
                        .role("status")
                        .label(held.clone())
                        .child(text(held).font(look::SMALL_STRONG).color(p.text)),
                ),
        ),
    )
}

fn pattern(s: &TransferStory) -> Pattern {
    Pattern::Transfer(Box::new(TransferPattern {
        board_key: "board".into(),
        lists: columns()
            .into_iter()
            .map(|column| ExpectedList {
                name: column.name.into(),
                most: column.most,
                items: (column.cards.iter())
                    .map(|card| ExpectedTransferItem {
                        key: format!("board/row/{}", card.name),
                        name: card.name.into(),
                        handle_key: format!("board/handle/{}", card.name),
                        handle_name: format!("Move {}", card.name),
                        enabled: !card.blocked,
                        select_key: s.boxes.then(|| format!("select/{}", card.name)),
                    })
                    .collect(),
            })
            .collect(),
        before_key: "before".into(),
        after_key: "after".into(),
        rtl: s.dir == LayoutDirection::RightToLeft,
        lists_key: "columns".into(),
        refuse_key: "refuse".into(),
        preview_key: "board/preview".into(),
    }))
}

const BOARD: &[Step] = &[
    Step::key(Press::Tab, "Tab onto Search's handle"),
    Step::key(Press::Space, "Space picks Search up"),
    Step::key(Press::Right, "Right moves it to Doing"),
    Step::key(Press::Space, "Space drops it, and Doing is full"),
    Step::key(Press::Tab, "Shift-Tab back onto Icons' handle").shift(),
    Step::key(Press::Space, "Space picks Icons up"),
    Step::key(Press::Right, "Right passes over the full Doing to Done"),
    Step::key(Press::Space, "Space drops it in Done"),
    Step::key(Press::Space, "Space picks it up again"),
    Step::key(Press::Left, "Left passes over Doing back to To do"),
    Step::key(Press::Escape, "Escape puts it back in Done"),
];

const RIGHT_TO_LEFT: &[Step] = &[
    Step::key(Press::Tab, "Tab onto Search's handle"),
    Step::key(Press::Space, "Space picks Search up"),
    Step::key(Press::Left, "Left moves it to Doing, right to left"),
    Step::key(Press::Down, "Down moves it below Docs"),
    Step::key(Press::Right, "Right moves it back to To do"),
    Step::key(Press::Enter, "Enter drops it"),
];

const SEVERAL: &[Step] = &[
    Step::key(Press::Tab, "Tab onto Search's checkbox"),
    Step::key(Press::Space, "Space checks Search"),
    Step::key(Press::Tab, "Tab onto Search's handle"),
    Step::key(Press::Tab, "Tab onto Billing's checkbox"),
    Step::key(Press::Tab, "Tab onto Billing's handle"),
    Step::key(Press::Tab, "Tab onto Login's checkbox"),
    Step::key(Press::Space, "Space checks Login"),
    Step::key(Press::Tab, "Tab onto Login's handle"),
    Step::key(Press::Space, "Space picks up both checked cards"),
    Step::key(Press::Right, "Right moves both to Doing, which takes each"),
    Step::key(
        Press::Space,
        "Space drops them, and Doing refuses a third card",
    ),
    Step::key(Press::Space, "Space picks them up again"),
    Step::key(Press::Right, "Right moves both to Doing"),
    Step::key(Press::Right, "Right moves both on to Done"),
    Step::key(Press::Space, "Space drops them in Done"),
];

pub static DEF: Def<TransferStory> = Def {
    path: "Lists/Transfer",
    init,
    view,
    poll: None,
    size: (1100.0, 520.0),
    widget: "board",
    variants: &[
        Variant {
            name: "Board",
            apply: |_| {},
            start: "before",
            script: BOARD,
            pattern: Some(pattern),
        },
        Variant {
            name: "Right to left",
            apply: |s| s.dir = LayoutDirection::RightToLeft,
            start: "before",
            script: RIGHT_TO_LEFT,
            pattern: Some(pattern),
        },
        Variant {
            name: "Several at once",
            apply: |s| s.boxes = true,
            start: "before",
            script: SEVERAL,
            pattern: Some(pattern),
        },
    ],
};
