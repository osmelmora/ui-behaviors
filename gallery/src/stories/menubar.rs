use rune::{Cx, El, Transition, Tx, row, text};
use rune_ui_behaviors::testing::{
    ExpectedBarItem, ExpectedEdge, ExpectedMenuItem, ExpectedMenuKind, ExpectedOrientation,
    MenubarPattern, Pattern, TypeaheadStep,
};
use rune_ui_behaviors::{Layer, MenuItemView, Menubar, MenubarItemView, Window, lens, window};
use ui_behaviors::menu::{Invocation, ItemKind};
use ui_behaviors::menubar::Input;
use ui_behaviors::popup::Popup;
use ui_behaviors::{Item, MenuItem, Orientation, Overlays};

use crate::look::{self, Mark, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    Appearance,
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

fn menu(name: &'static str, sub: Vec<Entry>) -> Entry {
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

fn rows() -> Vec<Entry> {
    let appearance = || ItemKind::Radio {
        group: Group::Appearance,
    };
    vec![
        menu(
            "File",
            vec![
                action("New document"),
                action("Open…"),
                menu(
                    "Open recent",
                    vec![action("Q3 roadmap"), action("Launch checklist")],
                ),
                action("Print…"),
            ],
        ),
        menu(
            "Edit",
            vec![
                off(action("Undo")),
                action("Redo"),
                action("Cut"),
                action("Copy"),
                action("Paste"),
            ],
        ),
        menu(
            "View",
            vec![
                leaf("Show ruler", ItemKind::Checkbox),
                leaf("Show word count", ItemKind::Checkbox),
                leaf("Light", appearance()),
                leaf("Dark", appearance()),
                leaf("System", appearance()),
            ],
        ),
        off(menu("Help", vec![action("About")])),
    ]
}

fn expected(rows: &[Entry]) -> Vec<ExpectedBarItem> {
    fn menu_items(rows: &[Entry]) -> Vec<ExpectedMenuItem> {
        rows.iter()
            .map(|e| {
                let kind = match &e.kind {
                    ItemKind::Action => ExpectedMenuKind::Action,
                    ItemKind::Checkbox => ExpectedMenuKind::Checkbox { checked: false },
                    ItemKind::Radio { group } => ExpectedMenuKind::Radio {
                        group: format!("{group:?}"),
                        checked: e.name == "System",
                    },
                    ItemKind::Submenu => ExpectedMenuKind::Submenu(menu_items(&e.sub)),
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
    let typing = |text: &str, expect: &str| TypeaheadStep {
        text: text.into(),
        after_pause: true,
        expect: expect.into(),
    };
    rows.iter()
        .map(|e| ExpectedBarItem {
            key: format!("{SCOPE}/row/{}", e.name),
            name: e.name.into(),
            enabled: e.enabled,
            menu: menu_items(&e.sub),
            typeahead: match e.name {
                "File" => vec![typing("p", "Print…"), typing("o", "Open…")],
                "Edit" => vec![typing("c", "Cut"), typing("c", "Copy")],
                "View" => vec![typing("d", "Dark")],
                _ => Vec::new(),
            },
        })
        .collect()
}

const SCOPE: &str = "menubar";
const NAME: &str = "Editor";

pub struct MenubarStory {
    overlays: Overlays,
    rows: Vec<Entry>,
    state: ui_behaviors::Menubar<&'static str, Group>,
    rtl: bool,
    log: Vec<&'static str>,
    outside: usize,
    slot: Slot,
}

staged!(MenubarStory);

const WINDOW: Window<MenubarStory> = window!(MenubarStory => overlays);

fn init() -> MenubarStory {
    let mut story = MenubarStory {
        overlays: Overlays::new(),
        rows: rows(),
        state: ui_behaviors::Menubar::new(),
        rtl: false,
        log: Vec::new(),
        outside: 0,
        slot: Slot::default(),
    };
    configure(&mut story, Orientation::Horizontal);
    story
}

fn configure(s: &mut MenubarStory, orientation: Orientation) {
    s.state = ui_behaviors::Menubar::new().with_orientation(orientation);
    let mut popup = Popup::new(ui_behaviors::Menubar::<&'static str, Group>::policy());
    let system = Input::SetRadio { key: "System" };
    let _ = s.state.apply(&s.rows, &mut popup, system);
}

fn bar_item(p: Pal, item: &MenubarItemView<'_, &'static str>) -> El {
    let ink = if item.disabled { p.faint } else { p.text };
    let item_look = row()
        .h(look::CONTROL)
        .px(12.0)
        .center()
        .radius(look::RADIUS)
        .fill(if item.open { p.accent_soft } else { p.surface })
        .press(p.press)
        .focus_ring(2.0, 0.0, p.accent)
        .child(text(item.label.to_string()).font(look::BODY).color(ink));
    match item.disabled {
        true => item_look,
        false => item_look.hover(p.hover),
    }
}

fn menu_item(p: Pal, item: &MenuItemView<'_, &'static str, Group>) -> El {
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

fn menubar(p: Pal) -> Menubar<MenubarStory, Vec<Entry>> {
    Menubar::new(SCOPE, WINDOW, lens!(MenubarStory => rows, state))
        .item(move |_, item| bar_item(p, item))
        .surface(move |_| look::surface(p).w(180.0))
        .menu_item(move |_, item| menu_item(p, item))
        .transition(Transition::none())
        .on_invoke(|s: &mut MenubarStory, invocation, _: &mut Tx| {
            let (Invocation::Action(key)
            | Invocation::Checkbox { key, .. }
            | Invocation::Radio { key, .. }) = invocation;
            s.log.push(key);
        })
}

fn view(s: &MenubarStory, cx: &mut Cx<MenubarStory>) -> El {
    let p = look::pal(cx);
    let mut layer = Layer::new(WINDOW, s).rtl(s.rtl);
    let bar = menubar(p)
        .view(s, cx, NAME, &mut layer)
        .gap(2.0)
        .padding(4.0)
        .radius(look::RADIUS + 2.0)
        .fill(p.surface)
        .outline(1.0, 0.0, p.line);
    let a_target_no_menu_covers =
        row().child(look::outside(p, s.outside, |s: &mut MenubarStory| {
            s.outside += 1
        }));
    let page = look::page(
        p,
        "Menubar",
        "One Tab stop. Left and Right move along the bar, Enter or Down opens a menu, and Left and Right in an open menu move to the next one. Once a menu is open, pointing at another item opens its menu.",
    )
    .child(a_target_no_menu_covers)
    .child(row().child(look::stop::<MenubarStory>(p, "before", "Before")))
    .child(row().child(bar))
    .child(row().child(look::stop::<MenubarStory>(p, "after", "After")))
    .child(look::log(p, "log", "Invoked", &s.log));
    layer
        .mount(page)
        .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
}

fn poll(s: &mut MenubarStory, now: f64, tx: &mut Tx) -> bool {
    WINDOW.poll(s, now, tx)
}

fn pattern(s: &MenubarStory) -> Pattern {
    Pattern::Menubar(Box::new(MenubarPattern {
        menubar_key: SCOPE.into(),
        name: NAME.into(),
        before_key: "before".into(),
        after_key: "after".into(),
        outside_key: "outside".into(),
        log_key: "log".into(),
        items: expected(&s.rows),
        orientation: match s.state.orientation() {
            Orientation::Horizontal => ExpectedOrientation::Horizontal,
            Orientation::Vertical => ExpectedOrientation::Vertical,
        },
        rtl: s.rtl,
        edge: ExpectedEdge::Wrap,
        rest: 0.3,
    }))
}

const EDITOR: &[Step] = &[
    Step::key(Press::Tab, "Tab onto File"),
    Step::key(Press::Right, "Right to Edit"),
    Step::key(Press::Enter, "Enter opens Edit on the disabled Undo"),
    Step::key(Press::Down, "Down to Redo"),
    Step::key(Press::Right, "Right opens View on Show ruler"),
    Step::key(Press::Space, "Space checks Show ruler and stays open"),
    Step::key(Press::Left, "Left goes back to Edit"),
    Step::key(Press::Escape, "Escape closes Edit, focus on its item"),
    Step::key(Press::Tab, "Tab leaves the bar"),
    Step::key(Press::Tab, "Shift Tab comes back to Edit").shift(),
];

const RIGHT_TO_LEFT: &[Step] = &[
    Step::key(Press::Tab, "Tab onto File"),
    Step::key(Press::Left, "Left is next, right to left: Edit"),
    Step::key(Press::Down, "Down opens Edit"),
    Step::key(Press::Left, "Left opens View"),
    Step::key(Press::Escape, "Escape closes View"),
];

const VERTICAL: &[Step] = &[
    Step::key(Press::Tab, "Tab onto File"),
    Step::key(Press::Down, "Down is next: Edit"),
    Step::key(Press::Right, "Right opens Edit beside it"),
    Step::key(Press::Left, "Left closes it, focus on Edit"),
    Step::key(Press::Down, "Down to View"),
    Step::key(Press::Enter, "Enter opens View"),
    Step::key(Press::Escape, "Escape closes View"),
];

pub static DEF: Def<MenubarStory> = Def {
    path: "Menus/Menubar",
    init,
    view,
    poll: Some(poll),
    size: (1000.0, 560.0),
    widget: SCOPE,
    variants: &[
        Variant {
            name: "Editor",
            apply: |s| configure(s, Orientation::Horizontal),
            start: "before",
            script: EDITOR,
            pattern: Some(pattern),
        },
        Variant {
            name: "Right to left",
            apply: |s| {
                s.rtl = true;
                configure(s, Orientation::Horizontal);
            },
            start: "before",
            script: RIGHT_TO_LEFT,
            pattern: Some(pattern),
        },
        Variant {
            name: "Vertical",
            apply: |s| configure(s, Orientation::Vertical),
            start: "before",
            script: VERTICAL,
            pattern: Some(pattern),
        },
    ],
};
