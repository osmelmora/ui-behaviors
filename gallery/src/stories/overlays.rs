//! Overlays/Dialog, Overlays/Popover and Overlays/Tooltip: popups that build their content
//! with their own layer level, and a hint beside a trigger.

use behaviors::Overlays;
use behaviors::popup::{CloseReason, Input};
use behaviors_rune::testing::{
    DialogPattern, ExpectedOption, OverlayFixture, Pattern, PopoverPattern, SelectInDialogPattern,
    TooltipPattern,
};
use behaviors_rune::{Dialog, Layer, PartKey, Popover, Select, Tooltip, Window, lens, window};
use rune::{Cx, El, Key, KeyEvent, Mods, TextEdit, Transition, Tx, col, el, row, text, text_input};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::stories::select::{Drink, drinks};
use crate::story::{Check, Def, Slot, Variant};

fn fixture(trigger: &str, name: &str) -> OverlayFixture {
    OverlayFixture {
        trigger_key: trigger.into(),
        before_key: "before".into(),
        after_key: "after".into(),
        name: name.into(),
        outside_key: "outside".into(),
    }
}

/// A focusable button named by how often it was pressed, which no popup covers.
fn outside<S: 'static>(p: Pal, presses: usize, press: fn(&mut S)) -> El {
    look::outside(p, presses, press).focusable(true)
}

fn dialog_surface(p: Pal) -> El {
    look::surface(p).w(340.0).padding(20.0).gap(12.0)
}

/// A button inside a popup's content: the kit's look with a key, a role and a name.
fn action(p: Pal, key: &str, words: &str) -> El {
    look::button(p, words)
        .key(key.to_owned())
        .role("button")
        .label(words.to_owned())
        .focusable(true)
}

/// What the dialog story's dialog is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DialogKind {
    Settings,
    Alert,
    /// A dialog with a select inside: a modal opened from another modal.
    Order,
}

pub struct DialogStory {
    overlays: Overlays,
    kind: DialogKind,
    locked: bool,
    outside: usize,
    drinks: Vec<Drink>,
    coffee: behaviors::Select<&'static str>,
    slot: Slot,
}

staged!(DialogStory);

const DIALOG_WINDOW: Window<DialogStory> = window!(DialogStory => overlays);

/// The alert dialog's least destructive action, where focus opens.
const KEEP: PartKey = PartKey("keep");

impl DialogKind {
    /// The trigger's name, and the dialog's title.
    fn name(self) -> &'static str {
        match self {
            DialogKind::Settings => "Settings",
            DialogKind::Alert => "Delete project",
            DialogKind::Order => "Order",
        }
    }

    fn description(self) -> &'static str {
        match self {
            DialogKind::Settings => "Changes apply at once.",
            DialogKind::Alert => "Its files go too, and this can't be undone.",
            DialogKind::Order => "Pick a drink, then apply.",
        }
    }
}

/// The dialog's wiring without its look, for handlers that close it.
fn dialog_wiring(kind: DialogKind) -> Dialog<DialogStory> {
    let dialog = match kind {
        DialogKind::Alert => Dialog::alert("settings", DIALOG_WINDOW, KEEP),
        _ => Dialog::new("settings", DIALOG_WINDOW),
    };
    dialog
        .transition(Transition::none())
        .dismissible(|s: &DialogStory| !s.locked)
}

fn settings(p: Pal, kind: DialogKind) -> Dialog<DialogStory> {
    dialog_wiring(kind)
        .trigger(move |_, t| look::trigger(p, t.name, t.open, 160.0))
        .surface(move |_| dialog_surface(p))
}

fn close_settings(s: &mut DialogStory, tx: &mut Tx) {
    dialog_wiring(s.kind).dispatch(s, Input::Close(CloseReason::Programmatic), tx);
}

fn coffee(p: Pal) -> Select<DialogStory, Vec<Drink>> {
    Select::new(
        "coffee",
        DIALOG_WINDOW,
        lens!(DialogStory => drinks, coffee),
    )
    .trigger(move |_, t| look::trigger(p, t.value.as_deref().unwrap_or("Pick one"), t.open, 180.0))
    .surface(move |_| look::surface(p).w(180.0))
    // A story has no app-level key handler, and keys in the open list don't reach the layer's
    // root, so the app's shortcut sits on the options too, which hold focus then.
    .row(move |_, r| look::list_row(p, &r.label, r.selected, false, r.disabled).on_key(shortcut))
    .highlight(look::highlight(p))
    .transition(Transition::none())
}

/// The app's own shortcut: Control K closes the dialog, as an app would on a timer or a
/// message.
fn shortcut(s: &mut DialogStory, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let closes = ev.key == Key::Text("k".into()) && ev.mods.ctrl;
    if closes {
        close_settings(s, tx);
    }
    closes
}

fn dialog_content(
    p: Pal,
    s: &DialogStory,
    cx: &mut Cx<DialogStory>,
    inner: &mut Layer<DialogStory>,
) -> El {
    let kind = s.kind;
    let lock = if s.locked {
        "Allow Escape"
    } else {
        "Refuse Escape"
    };
    let lock = action(p, "lock", lock)
        .w(130.0)
        .on_press(|s: &mut DialogStory| s.locked = !s.locked);
    let head = col()
        .gap(12.0)
        .child(inner.title(text(kind.name()).font(look::TITLE).color(p.text)))
        .child(inner.description(look::caption(p, kind.description())));
    let actions = match kind {
        DialogKind::Settings => row()
            .gap(8.0)
            .child(action(p, "rename", "Rename"))
            .child(lock)
            .child(action(p, "done", "Done").on_press_tx(close_settings)),
        DialogKind::Alert => row()
            .gap(8.0)
            .child(action(p, "delete", "Delete").on_press_tx(close_settings))
            .child(lock)
            .child(inner.cancel(
                KEEP,
                action(p, "keep", "Keep it").on_press_tx(close_settings),
            )),
        DialogKind::Order => row()
            .gap(8.0)
            .center_y()
            .child(coffee(p).view(s, cx, "Coffee", inner))
            .child(action(p, "apply", "Apply").on_press_tx(close_settings)),
    };
    head.child(actions)
}

fn dialog_view(s: &DialogStory, cx: &mut Cx<DialogStory>) -> El {
    let p = look::pal(cx);
    let mut layer = Layer::new(DIALOG_WINDOW, s).on_key(shortcut);
    let dialog = settings(p, s.kind).view(s, cx, s.kind.name(), &mut layer, move |s, cx, inner| {
        dialog_content(p, s, cx, inner)
    });
    let page = look::page(p, "Dialog", "Return or Space opens it. Escape closes it and focus goes back to the button. On this stage Tab can leave it for the side column, a Playground limit.")
        .child(row().child(outside(p, s.outside, |s: &mut DialogStory| s.outside += 1)))
        .child(row().child(look::stop::<DialogStory>(p, "before", "Before")))
        .child(row().child(dialog))
        .child(row().child(look::stop::<DialogStory>(p, "after", "After")));
    layer
        .mount(page)
        .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
}

fn dialog_poll(s: &mut DialogStory, now: f64, tx: &mut Tx) -> bool {
    DIALOG_WINDOW.poll(s, now, tx)
}

fn dialog_pattern(s: &DialogStory) -> Pattern {
    let (initial, stops, close) = match s.kind {
        DialogKind::Alert => (
            "settings/keep",
            ["delete", "lock", "settings/keep"],
            "settings/keep",
        ),
        _ => ("rename", ["rename", "lock", "done"], "done"),
    };
    let pattern = DialogPattern {
        fixture: fixture("settings", s.kind.name()),
        title: s.kind.name().into(),
        description: Some(s.kind.description().into()),
        initial_focus: initial.into(),
        stops: stops.map(String::from).into(),
        close_key: close.into(),
        refuse_toggle: Some("lock".into()),
    };
    match s.kind {
        DialogKind::Alert => Pattern::AlertDialog(pattern),
        _ => Pattern::Dialog(pattern),
    }
}

fn order_pattern(s: &DialogStory) -> Pattern {
    Pattern::SelectInDialog(SelectInDialogPattern {
        dialog: fixture("settings", s.kind.name()),
        title: s.kind.name().into(),
        select_key: "coffee".into(),
        select_name: "Coffee".into(),
        options: s
            .drinks
            .iter()
            .map(|d| ExpectedOption {
                name: d.name.into(),
                enabled: d.enabled,
            })
            .collect(),
        after_select_key: "apply".into(),
        close_dialog_key: Key::Text("k".into()),
        close_dialog_mods: Mods {
            ctrl: true,
            ..Mods::default()
        },
    })
}

const DIALOG_SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to the button"),
    Step::key(Press::Enter, "Return opens it on its first control"),
    Step::key(Press::Tab, "Tab"),
    Step::key(Press::Tab, "Tab"),
    Step::key(Press::Tab, "Tab from the last control"),
    Step::key(Press::Tab, "Shift Tab").shift(),
    Step::key(Press::Escape, "Escape closes it, focus goes back"),
];

const ALERT_SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to the button"),
    Step::key(Press::Enter, "Return opens it on Keep it, the safe choice"),
    Step::key(Press::Tab, "Shift Tab").shift(),
    Step::key(Press::Space, "Space refuses Escape"),
    Step::key(Press::Escape, "Escape is refused, it stays open"),
    Step::key(Press::Space, "Space allows Escape again"),
    Step::key(Press::Escape, "Escape closes it, focus goes back"),
];

const ORDER_SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to the button"),
    Step::key(Press::Enter, "Return opens the dialog on the select"),
    Step::key(Press::Space, "Space opens the list over the dialog"),
    Step::key(Press::Down, "Down to the next option"),
    Step::key(Press::Escape, "Escape closes only the list"),
    Step::key(Press::Escape, "Escape closes the dialog"),
];

fn with_kind(kind: DialogKind) -> DialogStory {
    DialogStory {
        overlays: Overlays::new(),
        kind,
        locked: false,
        outside: 0,
        drinks: drinks(),
        coffee: behaviors::Select::new(Some("Latte")),
        slot: Slot::default(),
    }
}

pub static DIALOG: Def<DialogStory> = Def {
    path: "Overlays/Dialog",
    init: || with_kind(DialogKind::Settings),
    view: dialog_view,
    poll: Some(dialog_poll),
    size: (720.0, 520.0),
    widget: "settings",
    variants: &[
        Variant {
            name: "Dialog",
            apply: |_| {},
            start: "before",
            script: DIALOG_SCRIPT,
            check: Check::Pattern(dialog_pattern),
        },
        Variant {
            name: "Alert dialog",
            apply: |s| s.kind = DialogKind::Alert,
            start: "before",
            script: ALERT_SCRIPT,
            check: Check::Pattern(dialog_pattern),
        },
        Variant {
            name: "Select inside",
            apply: |s| s.kind = DialogKind::Order,
            start: "before",
            script: ORDER_SCRIPT,
            check: Check::Pattern(order_pattern),
        },
    ],
};

pub struct PopoverStory {
    overlays: Overlays,
    name: TextEdit,
    mail: TextEdit,
    outside: usize,
    kept: usize,
    slot: Slot,
}

staged!(PopoverStory);

const POPOVER_WINDOW: Window<PopoverStory> = window!(PopoverStory => overlays);

fn field(p: Pal, key: &str, words: &str, edit: &TextEdit) -> El {
    text_input(edit, look::BODY)
        .key(key.to_owned())
        .label(words.to_owned())
        .single_line()
        .w(200.0)
        .h(look::CONTROL)
        .px(8.0)
        .radius(look::RADIUS)
        .fill(p.sunken)
        .color(p.text)
        .focus_within_ring(2.0, 0.0, p.accent)
}

fn popover_view(s: &PopoverStory, cx: &mut Cx<PopoverStory>) -> El {
    let p = look::pal(cx);
    let mut layer = Layer::new(POPOVER_WINDOW, s);
    let popover = Popover::new("filters", POPOVER_WINDOW)
        .trigger(move |_, t| look::trigger(p, t.name, t.open, 140.0))
        .surface(move |_| look::surface(p).w(240.0).padding(14.0).gap(10.0))
        .transition(Transition::none())
        .view(s, cx, "Filters", &mut layer, |s, _, inner| {
            col()
                .gap(10.0)
                .child(row().child(action(p, &inner.key("first"), "Clear")))
                .child(inner.field(
                    field(p, "name", "Name", &s.name).on_edit(|s: &mut PopoverStory| &mut s.name),
                ))
                .child(inner.field(
                    field(p, "mail", "Mail", &s.mail).on_edit(|s: &mut PopoverStory| &mut s.mail),
                ))
                .child(
                    row()
                        .gap(8.0)
                        .child(action(p, "apply", "Apply"))
                        .child(action(p, &inner.key("last"), "Close")),
                )
        });
    let unkeyed = look::button(p, "No key")
        .role("button")
        .label("No key")
        .focusable(true);
    let kept = look::button(p, &format!("Keeps focus, pressed {}", s.kept))
        .w(220.0)
        .key("kept")
        .role("button")
        .label(s.kept.to_string())
        .preserve_focus_on_press(true)
        .on_press(|s: &mut PopoverStory| s.kept += 1);
    let page = look::page(p, "Popover", "A non-modal popup: Tab flows through it and on to the page, focus leaving closes it, Escape closes it from inside.")
        .child(row().gap(10.0).child(outside(p, s.outside, |s: &mut PopoverStory| s.outside += 1)).child(el().key("unkeyed-box").child(unkeyed)).child(kept))
        .child(row().child(look::stop::<PopoverStory>(p, "before", "Before")))
        .child(row().child(popover))
        .child(row().child(look::stop::<PopoverStory>(p, "after", "After")));
    layer
        .mount(page)
        .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
}

fn popover_poll(s: &mut PopoverStory, now: f64, tx: &mut Tx) -> bool {
    POPOVER_WINDOW.poll(s, now, tx)
}

fn popover_pattern(_: &PopoverStory) -> Pattern {
    Pattern::Popover(PopoverPattern {
        fixture: fixture("filters", "Filters"),
        stops: ["filters/first", "name", "mail", "apply", "filters/last"]
            .map(String::from)
            .into(),
        app_keyed_stop: "apply".into(),
        unkeyed_outside_box: "unkeyed-box".into(),
        keeps_focus_key: "kept".into(),
    })
}

const POPOVER_SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to the button"),
    Step::key(Press::Enter, "Return opens it on its first control"),
    Step::key(Press::Tab, "Tab to the name field"),
    Step::key(Press::Text("A"), "Typing stays in the field"),
    Step::key(Press::Escape, "Escape closes it, focus goes back"),
    Step::key(Press::Space, "Space opens it again"),
    Step::key(Press::Tab, "Shift Tab back to Clear").shift(),
    Step::key(Press::Tab, "Shift Tab to its button, still open").shift(),
    Step::key(Press::Tab, "Shift Tab to Before: focus left, so it closes").shift(),
];

pub static POPOVER: Def<PopoverStory> = Def {
    path: "Overlays/Popover",
    init: || PopoverStory {
        overlays: Overlays::new(),
        name: TextEdit::default(),
        mail: TextEdit::default(),
        outside: 0,
        kept: 0,
        slot: Slot::default(),
    },
    view: popover_view,
    poll: Some(popover_poll),
    size: (720.0, 520.0),
    widget: "filters",
    variants: &[Variant {
        name: "Flow",
        apply: |_| {},
        start: "before",
        script: POPOVER_SCRIPT,
        check: Check::Pattern(popover_pattern),
    }],
};

pub struct TooltipStory {
    overlays: Overlays,
    saved: usize,
    slot: Slot,
}

staged!(TooltipStory);

const TOOLTIP_WINDOW: Window<TooltipStory> = window!(TooltipStory => overlays);

fn tip(p: Pal, words: &'static str) -> Tooltip<TooltipStory> {
    Tooltip::new(TOOLTIP_WINDOW)
        .transition(Transition::none())
        .content(move |_| {
            row()
                .px(8.0)
                .py(4.0)
                .radius(4.0)
                .fill(p.text)
                .child(text(words).font(look::SMALL).color(p.page))
        })
}

fn tooltip_view(s: &TooltipStory, cx: &mut Cx<TooltipStory>) -> El {
    let p = look::pal(cx);
    let mut layer = Layer::new(TOOLTIP_WINDOW, s);
    let save = tip(p, "Saves the file").view(
        s,
        &mut layer,
        "save",
        look::button(p, "Save")
            .role("button")
            .label("Save")
            .focusable(true),
        |s: &mut TooltipStory, _| s.saved += 1,
    );
    let open = tip(p, "Opens a file").view_without_press(
        s,
        &mut layer,
        "open",
        look::button(p, "Open")
            .role("button")
            .label("Open")
            .focusable(true),
    );
    let page = look::page(p, "Tooltip", "Hover rests 0.6 s before it shows, keyboard focus shows it at once. A second trigger within 0.4 s shows its own at once.")
        .child(row().child(look::stop::<TooltipStory>(p, "before", "Before")))
        .child(row().gap(20.0).pt(30.0).child(save).child(open))
        .child(el().key("away").w(240.0).h(60.0).child(look::caption(p, "Nothing here.")));
    layer
        .mount(page)
        .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
}

fn tooltip_poll(s: &mut TooltipStory, now: f64, tx: &mut Tx) -> bool {
    TOOLTIP_WINDOW.poll(s, now, tx)
}

fn tooltip_pattern(_: &TooltipStory) -> Pattern {
    Pattern::Tooltip(TooltipPattern {
        trigger_key: "save".into(),
        second_trigger_key: "open".into(),
        before_key: "before".into(),
        away_key: "away".into(),
        text: "Saves the file".into(),
        second_text: "Opens a file".into(),
        delay: 0.6,
        warm_for: 0.4,
        leave_grace: 0.1,
    })
}

const TOOLTIP_SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to Save shows its tooltip"),
    Step::key(Press::Tab, "Tab to Open shows its own"),
    Step::key(Press::Escape, "Escape hides it"),
    Step::key(Press::Tab, "Shift Tab back to Save").shift(),
];

pub static TOOLTIP: Def<TooltipStory> = Def {
    path: "Overlays/Tooltip",
    init: || TooltipStory {
        overlays: Overlays::new(),
        saved: 0,
        slot: Slot::default(),
    },
    view: tooltip_view,
    poll: Some(tooltip_poll),
    size: (720.0, 480.0),
    widget: "save",
    variants: &[Variant {
        name: "Two triggers",
        apply: |_| {},
        start: "before",
        script: TOOLTIP_SCRIPT,
        check: Check::Pattern(tooltip_pattern),
    }],
};
