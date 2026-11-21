//! Menus/Menu button and Menus/Context menu: one menu with submenus, opened from a button or
//! from an area by a right-click, the Menu key or Shift+F10.

use behaviors::menu::{Invocation, ItemKind};
use behaviors::{Item, Menu, MenuItem, Overlays};
use behaviors_rune::testing::{
    ContextMenuPattern, ExpectedMenuItem, ExpectedMenuKind, Pattern, PopupFixture, SubmenuPattern,
};
use behaviors_rune::{ContextMenu, Layer, MenuButton, MenuItemView, Window, lens, window};
use rune::{Cx, Direction, El, Transition, Tx, col, row, text};

use crate::look::{self, Mark, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Check, Def, Slot, Variant};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    Sort,
}

pub struct Entry {
    name: &'static str,
    kind: ItemKind<Group>,
    enabled: bool,
    sub: Vec<Entry>,
}

impl Item for Entry {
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

impl MenuItem for Entry {
    type Group = Group;
    fn kind(&self) -> ItemKind<Group> {
        self.kind.clone()
    }
    fn submenu(&self) -> Option<&Vec<Entry>> {
        Some(&self.sub)
    }
}

fn leaf(name: &'static str, kind: ItemKind<Group>) -> Entry {
    Entry {
        name,
        kind,
        enabled: true,
        sub: Vec::new(),
    }
}

fn action(name: &'static str) -> Entry {
    leaf(name, ItemKind::Action)
}

fn submenu(name: &'static str, sub: Vec<Entry>) -> Entry {
    Entry {
        name,
        kind: ItemKind::Submenu,
        enabled: true,
        sub,
    }
}

fn off(entry: Entry) -> Entry {
    Entry {
        enabled: false,
        ..entry
    }
}

/// Every row's name is unique across the tree: a menu keys its rows by name at every level.
fn entries() -> Vec<Entry> {
    let sort = || ItemKind::Radio { group: Group::Sort };
    let more = vec![
        leaf("Word wrap", ItemKind::Checkbox),
        leaf("Sort by name", sort()),
        leaf("Sort by size", sort()),
        submenu("Advanced", vec![action("Reset layout")]),
    ];
    vec![
        action("New file"),
        submenu(
            "Share",
            vec![
                off(action("Message")),
                action("Email"),
                submenu("More", more),
            ],
        ),
        submenu("Export", vec![action("PDF"), action("PNG")]),
        off(submenu("Archive", vec![action("Never")])),
        submenu(
            "Recent",
            vec![off(action("Nothing yet")), off(action("Nothing older"))],
        ),
        action("Close"),
    ]
}

/// The items as the pattern expects them, from the same rows.
fn expected(rows: &[Entry]) -> Vec<ExpectedMenuItem> {
    rows.iter()
        .map(|e| {
            let kind = match &e.kind {
                ItemKind::Action => ExpectedMenuKind::Action,
                ItemKind::Checkbox => ExpectedMenuKind::Checkbox { checked: false },
                ItemKind::Radio { group } => ExpectedMenuKind::Radio {
                    group: format!("{group:?}"),
                    checked: false,
                },
                ItemKind::Submenu => ExpectedMenuKind::Submenu(expected(&e.sub)),
            };
            ExpectedMenuItem {
                name: e.name.into(),
                enabled: e.enabled,
                closes: kind == ExpectedMenuKind::Action,
                kind,
            }
        })
        .collect()
}

fn item<S>(p: Pal) -> impl Fn(&S, &MenuItemView<'_, &'static str, Group>) -> El + 'static {
    move |_, item| {
        let mark = match (&item.kind, item.checked) {
            (ItemKind::Checkbox, Some(on)) => Mark::Check(on),
            (ItemKind::Radio { .. }, Some(on)) => Mark::Radio(on),
            _ => Mark::None,
        };
        look::menu_row(
            p,
            &item.label,
            mark,
            item.active,
            item.disabled,
            item.expanded,
        )
    }
}

/// Narrower than 150 points: the context menu check right-clicks again 150 points to the right
/// of its first right-click and expects that point to be off the open menu.
fn surface(p: Pal) -> El {
    look::surface(p).w(144.0)
}

fn log_invocation(log: &mut Vec<&'static str>, invocation: Invocation<&'static str, Group>) {
    let (Invocation::Action(key)
    | Invocation::Checkbox { key, .. }
    | Invocation::Radio { key, .. }) = invocation;
    log.push(key);
}

pub struct MenuStory {
    overlays: Overlays,
    entries: Vec<Entry>,
    menu: Menu<&'static str, Group>,
    rtl: bool,
    log: Vec<&'static str>,
    outside: usize,
    slot: Slot,
}

staged!(MenuStory);

const MENU_WINDOW: Window<MenuStory> = window!(MenuStory => overlays);

fn menu_button(p: Pal) -> MenuButton<MenuStory, Vec<Entry>> {
    MenuButton::new("file", MENU_WINDOW, lens!(MenuStory => entries, menu))
        .trigger(move |_, t| look::trigger(p, t.name, t.open, 120.0))
        .surface(move |_| surface(p))
        .item(item(p))
        .transition(Transition::none())
        .on_invoke(|s: &mut MenuStory, invocation, _: &mut Tx| {
            log_invocation(&mut s.log, invocation)
        })
}

fn menu_view(s: &MenuStory, cx: &mut Cx<MenuStory>) -> El {
    let p = look::pal(cx);
    let mut layer = Layer::new(MENU_WINDOW, s).rtl(s.rtl);
    let button = menu_button(p).view(s, cx, "File", &mut layer);
    let page = look::page(p, "Menu button", "Enter, Space or Down opens on the first item. The forward arrow opens a submenu, the back arrow and Escape close one level.")
        .child(row().child(look::outside(p, s.outside, |s: &mut MenuStory| s.outside += 1)))
        .child(row().child(look::stop::<MenuStory>(p, "before", "Before")))
        .child(row().child(button))
        .child(row().child(look::stop::<MenuStory>(p, "after", "After")))
        .child(look::log(p, "log", "Invoked", &s.log));
    layer
        .mount(page)
        .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
}

fn menu_poll(s: &mut MenuStory, now: f64, tx: &mut Tx) -> bool {
    MENU_WINDOW.poll(s, now, tx)
}

fn menu_pattern(s: &MenuStory) -> Pattern {
    Pattern::Submenu(SubmenuPattern {
        fixture: PopupFixture {
            trigger_key: "file".into(),
            before_key: "before".into(),
            after_key: "after".into(),
            name: "File".into(),
            outside_key: "outside".into(),
            log_key: "log".into(),
        },
        items: expected(&s.entries),
        rtl: s.rtl,
        open_delay: 0.1,
        rest: 0.3,
    })
}

const MENU_SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to the button"),
    Step::key(Press::Enter, "Enter opens on the first item"),
    Step::key(Press::Down, "Down to Share"),
    Step::key(Press::Right, "Right opens Share past the disabled Message"),
    Step::key(Press::Down, "Down to More"),
    Step::key(Press::Right, "Right opens More"),
    Step::key(Press::Space, "Space checks Word wrap and stays open"),
    Step::key(Press::Left, "Left closes More"),
    Step::key(Press::Escape, "Escape closes Share"),
    Step::key(Press::Escape, "Escape closes the menu"),
];

fn menu_init() -> MenuStory {
    MenuStory {
        overlays: Overlays::new(),
        entries: entries(),
        menu: Menu::new(),
        rtl: false,
        log: Vec::new(),
        outside: 0,
        slot: Slot::default(),
    }
}

const MENU_SCRIPT_RTL: &[Step] = &[
    Step::key(Press::Tab, "Tab to the button"),
    Step::key(Press::Enter, "Enter opens on the first item"),
    Step::key(Press::Down, "Down to Share"),
    Step::key(Press::Left, "Left opens Share, right to left"),
    Step::key(Press::Down, "Down to More"),
    Step::key(Press::Left, "Left opens More"),
    Step::key(Press::Right, "Right closes More"),
    Step::key(Press::Escape, "Escape closes Share"),
    Step::key(Press::Escape, "Escape closes the menu"),
];

pub static MENU_BUTTON: Def<MenuStory> = Def {
    path: "Menus/Menu button",
    init: menu_init,
    view: menu_view,
    poll: Some(menu_poll),
    size: (1000.0, 560.0),
    widget: "file",
    variants: &[
        Variant {
            name: "Left to right",
            apply: |_| {},
            start: "before",
            script: MENU_SCRIPT,
            check: Check::Pattern(menu_pattern),
        },
        Variant {
            name: "Right to left",
            apply: |s| s.rtl = true,
            start: "before",
            script: MENU_SCRIPT_RTL,
            check: Check::Pattern(menu_pattern),
        },
    ],
};

pub struct ContextStory {
    overlays: Overlays,
    entries: Vec<Entry>,
    menu: Menu<&'static str, Group>,
    log: Vec<&'static str>,
    outside: usize,
    slot: Slot,
}

staged!(ContextStory);

const CONTEXT_WINDOW: Window<ContextStory> = window!(ContextStory => overlays);

fn context_menu(p: Pal) -> ContextMenu<ContextStory, Vec<Entry>> {
    ContextMenu::new(
        "files",
        CONTEXT_WINDOW,
        lens!(ContextStory => entries, menu),
    )
    .surface(move |_| surface(p))
    .item(item(p))
    .transition(Transition::none())
    .on_invoke(|s: &mut ContextStory, invocation, _: &mut Tx| {
        log_invocation(&mut s.log, invocation)
    })
}

fn context_view(s: &ContextStory, cx: &mut Cx<ContextStory>) -> El {
    let p = look::pal(cx);
    let mut layer = Layer::new(CONTEXT_WINDOW, s);
    let area = col()
        .w(340.0)
        .h(150.0)
        .padding(14.0)
        .gap(10.0)
        .radius(look::RADIUS)
        .fill(p.surface)
        .outline(1.0, 0.0, p.line)
        .child(look::caption(p, "Right-click anywhere in this area, or focus Rename and press Shift F10 or the Menu key."))
        .child(row().gap(8.0).child(look::stop::<ContextStory>(p, "inner", "Rename")).child(look::stop::<ContextStory>(p, "duplicate", "Duplicate")));
    let area = context_menu(p).view(s, cx, "File actions", area, &mut layer);
    let page = look::page(p, "Context menu", "The same menu as the menu button, opened at the pointer or at the focused control. Escape gives focus back.")
        // Above the area: the menu opens down from where it is asked for, over what lies below.
        .child(row().child(look::outside(p, s.outside, |s: &mut ContextStory| s.outside += 1)))
        .child(row().child(look::stop::<ContextStory>(p, "before", "Before")))
        .child(row().child(area))
        .child(look::log(p, "log", "Invoked", &s.log));
    layer
        .mount(page.dir(Direction::Ltr))
        .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
}

fn context_poll(s: &mut ContextStory, now: f64, tx: &mut Tx) -> bool {
    CONTEXT_WINDOW.poll(s, now, tx)
}

fn context_pattern(s: &ContextStory) -> Pattern {
    Pattern::ContextMenu(ContextMenuPattern {
        area_key: "files".into(),
        name: "File actions".into(),
        before_key: "before".into(),
        inner_key: "inner".into(),
        outside_key: "outside".into(),
        log_key: "log".into(),
        items: expected(&s.entries),
    })
}

const CONTEXT_SCRIPT: &[Step] = &[
    Step::key(Press::F10, "Shift F10 opens the menu at Rename").shift(),
    Step::key(Press::Down, "Down to Share"),
    Step::key(Press::Down, "Down to Export"),
    Step::key(Press::Right, "Right opens Export"),
    Step::key(Press::Enter, "Enter invokes PDF and closes the menu"),
    Step::key(Press::Menu, "The Menu key opens it again"),
    Step::key(Press::Escape, "Escape closes it, focus goes back"),
];

pub static CONTEXT_MENU: Def<ContextStory> = Def {
    path: "Menus/Context menu",
    init: || ContextStory {
        overlays: Overlays::new(),
        entries: entries(),
        menu: Menu::new(),
        log: Vec::new(),
        outside: 0,
        slot: Slot::default(),
    },
    view: context_view,
    poll: Some(context_poll),
    size: (1000.0, 600.0),
    widget: "files",
    variants: &[Variant {
        name: "Over an area",
        apply: |_| {},
        start: "inner",
        script: CONTEXT_SCRIPT,
        check: Check::Pattern(context_pattern),
    }],
};
