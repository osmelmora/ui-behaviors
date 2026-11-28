mod common;

use common::*;
use ui_behaviors::menu::{self, ItemKind};
use ui_behaviors::overlay::{Overlays, PopupId, Within};
use ui_behaviors::popup::{CloseReason, Input, Opener, OpeningKey, Popup, PopupKind, PopupPolicy};
use ui_behaviors::{Item, KeyName, LayoutDirection, Menu, MenuItem, Select, select};

const ENTER: Opener = Opener::Keyboard(OpeningKey::Enter);
const SETTINGS: PopupId = PopupId("settings");
const FRUIT: PopupId = PopupId("fruit");
const EDIT: PopupId = PopupId("edit");

fn transact<R>(
    overlays: &mut Overlays,
    id: PopupId,
    within: Within,
    policy: PopupPolicy,
    drive: impl FnOnce(&mut Popup) -> R,
) -> R {
    let mut popup = overlays.popup(id, policy);
    let out = drive(&mut popup);
    let _ = overlays.commit(id, within, popup, 0.0);
    out
}

fn dialog(overlays: &mut Overlays, input: Input) {
    let policy = PopupPolicy::preset(PopupKind::Dialog);
    transact(overlays, SETTINGS, Within::PAGE, policy, |popup| {
        popup.apply(input)
    });
}

struct Fruit {
    rows: Vec<Row>,
    select: Select<&'static str>,
}

impl Fruit {
    fn new() -> Self {
        Fruit {
            rows: rows(common::FRUIT),
            select: Select::new(None),
        }
    }

    fn drive<R>(
        &mut self,
        overlays: &mut Overlays,
        drive: impl FnOnce(&[Row], &mut Select<&'static str>, &mut Popup) -> R,
    ) -> R {
        let policy = Select::<&'static str>::policy();
        transact(overlays, FRUIT, Within::popup(SETTINGS), policy, |popup| {
            drive(&self.rows, &mut self.select, popup)
        })
    }

    fn open(&mut self, overlays: &mut Overlays) {
        let _ = self.drive(overlays, |rows, select, popup| {
            select.apply(rows, popup, select::Input::Open(ENTER))
        });
    }

    fn type_in_list(&mut self, overlays: &mut Overlays, text: &'static str, now: f64) {
        let _ = self.drive(overlays, |rows, select, popup| {
            select.on_popup_key(rows, popup, &press(KeyName::Text(text), PLAIN, now), PAGE)
        });
    }

    fn type_on_trigger(&mut self, overlays: &mut Overlays, text: &'static str, now: f64) {
        let _ = self.drive(overlays, |rows, select, popup| {
            select.on_trigger_key(rows, popup, &press(KeyName::Text(text), PLAIN, now))
        });
    }

    fn active(&self, overlays: &Overlays) -> Option<&'static str> {
        let popup = overlays.popup(FRUIT, Select::<&'static str>::policy());
        self.select
            .active(&self.rows[..], &popup)
            .map(|i| self.rows[i].label)
    }
}

#[test]
fn a_select_its_dialog_closed_searches_from_scratch_when_reopened() {
    let mut overlays = Overlays::new();
    let mut fruit = Fruit::new();
    dialog(&mut overlays, Input::Open(ENTER));
    fruit.open(&mut overlays);
    fruit.type_in_list(&mut overlays, "b", 0.0);
    assert_eq!(fruit.active(&overlays), Some("Banana"));

    dialog(&mut overlays, Input::Close(CloseReason::Programmatic));
    assert!(!overlays.is_open(FRUIT), "the cascade closed it");
    assert_eq!(fruit.active(&overlays), None);

    dialog(&mut overlays, Input::Open(ENTER));
    fruit.open(&mut overlays);
    assert_eq!(fruit.active(&overlays), Some("Apple"));
    fruit.type_in_list(&mut overlays, "c", 0.1);
    assert_eq!(
        fruit.active(&overlays),
        Some("Cherry"),
        "it searched \"c\", not \"bc\""
    );
}

#[test]
fn typing_on_the_closed_trigger_after_a_cascade_starts_a_new_query() {
    let mut overlays = Overlays::new();
    let mut fruit = Fruit::new();
    dialog(&mut overlays, Input::Open(ENTER));
    fruit.open(&mut overlays);
    fruit.type_in_list(&mut overlays, "b", 0.0);
    dialog(&mut overlays, Input::Close(CloseReason::Programmatic));
    dialog(&mut overlays, Input::Open(ENTER));

    fruit.type_on_trigger(&mut overlays, "c", 0.1);
    assert_eq!(fruit.select.value(), Some(&"Cherry"));
}

#[derive(Clone)]
struct Action(&'static str);

impl Item for Action {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.0
    }
    fn label(&self) -> &str {
        self.0
    }
}

impl MenuItem for Action {
    type Group = ();
    fn kind(&self) -> ItemKind<()> {
        ItemKind::Action
    }
}

#[test]
fn a_menu_another_modal_took_over_opens_on_its_seed_again() {
    let mut overlays = Overlays::new();
    let rows = [Action("Cut"), Action("Copy"), Action("Paste")];
    let mut edit = Menu::<&'static str, ()>::new();
    let policy = Menu::<&'static str, ()>::policy();
    let mut drive = |overlays: &mut Overlays,
                     drive: &dyn Fn(&mut Menu<&'static str, ()>, &mut Popup)|
     -> Option<&'static str> {
        transact(overlays, EDIT, Within::PAGE, policy, |popup| {
            drive(&mut edit, popup);
            edit.active(&rows[..], popup).map(|i| rows[i].0)
        })
    };
    let down = press(KeyName::Down, PLAIN, 0.0);

    let active = drive(&mut overlays, &|menu, popup| {
        let _ = menu.apply(&rows[..], popup, menu::Input::Open(ENTER));
        let _ = menu.on_popup_key(
            &rows[..],
            popup,
            &menu::Level::Root,
            &down,
            PAGE,
            LayoutDirection::LeftToRight,
        );
    });
    assert_eq!(active, Some("Copy"));

    dialog(&mut overlays, Input::Open(ENTER));
    assert!(!overlays.is_open(EDIT), "the dialog took it over");

    let active = drive(&mut overlays, &|menu, popup| {
        let _ = menu.apply(&rows[..], popup, menu::Input::Open(Opener::Press));
    });
    assert_eq!(active, None, "a press opens on the menu itself");

    dialog(&mut overlays, Input::Open(ENTER));
    let active = drive(&mut overlays, &|menu, popup| {
        let _ = menu.apply(&rows[..], popup, menu::Input::Open(ENTER));
    });
    assert_eq!(active, Some("Cut"));
}
