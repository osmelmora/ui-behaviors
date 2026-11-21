//! Overlays/Dialog, Overlays/Popover and Overlays/Tooltip: popups that build their content
//! with their own layer level, and a hint beside a trigger.

use behaviors::Overlays;
use behaviors::popup::{CloseReason, Input};
use behaviors_rune::testing::{
    DialogPattern, OverlayFixture, Pattern, PopoverPattern, TooltipPattern,
};
use behaviors_rune::{Dialog, Layer, Popover, Tooltip, Window, window};
use rune::{Cx, El, TextEdit, Transition, Tx, col, el, row, text, text_input};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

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

pub struct DialogStory {
    overlays: Overlays,
    locked: bool,
    outside: usize,
    slot: Slot,
}

staged!(DialogStory);

const DIALOG_WINDOW: Window<DialogStory> = window!(DialogStory => overlays);

fn settings(p: Pal) -> Dialog<DialogStory> {
    Dialog::new("settings", DIALOG_WINDOW)
        .trigger(move |_, t| look::trigger(p, t.name, t.open, 140.0))
        .surface(move |_| dialog_surface(p))
        .transition(Transition::none())
        .dismissible(|s: &DialogStory| !s.locked)
}

fn close_settings(s: &mut DialogStory, tx: &mut Tx) {
    Dialog::new("settings", DIALOG_WINDOW).dispatch(s, Input::Close(CloseReason::Programmatic), tx);
}

fn dialog_view(s: &DialogStory, cx: &mut Cx<DialogStory>) -> El {
    let p = look::pal(cx);
    let mut layer = Layer::new(DIALOG_WINDOW, s);
    let dialog = settings(p).view(s, cx, "Settings", &mut layer, move |s, _, inner| {
        let lock = if s.locked {
            "Allow Escape"
        } else {
            "Refuse Escape"
        };
        col()
            .gap(12.0)
            .child(inner.title(text("Settings").font(look::TITLE).color(p.text)))
            .child(inner.description(look::caption(p, "Changes apply at once.")))
            .child(
                row()
                    .gap(8.0)
                    .child(action(p, "rename", "Rename"))
                    .child(
                        action(p, "lock", lock)
                            .w(130.0)
                            .on_press(|s: &mut DialogStory| s.locked = !s.locked),
                    )
                    .child(action(p, "done", "Done").on_press_tx(close_settings)),
            )
    });
    let page = look::page(p, "Dialog", "Return or Space opens it on its first control. Escape closes it and focus goes back to the button. On this stage Tab can leave it for the side column, a Playground limit.")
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

fn dialog_pattern(_: &DialogStory) -> Pattern {
    Pattern::Dialog(DialogPattern {
        fixture: fixture("settings", "Settings"),
        title: "Settings".into(),
        description: Some("Changes apply at once.".into()),
        initial_focus: "rename".into(),
        stops: vec!["rename".into(), "lock".into(), "done".into()],
        close_key: "done".into(),
        refuse_toggle: Some("lock".into()),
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

pub static DIALOG: Def<DialogStory> = Def {
    path: "Overlays/Dialog",
    init: || DialogStory {
        overlays: Overlays::new(),
        locked: false,
        outside: 0,
        slot: Slot::default(),
    },
    view: dialog_view,
    poll: Some(dialog_poll),
    size: (720.0, 520.0),
    widget: "settings",
    variants: &[Variant {
        name: "Dialog",
        apply: |_| {},
        start: "before",
        script: DIALOG_SCRIPT,
        pattern: dialog_pattern,
    }],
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
        pattern: popover_pattern,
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
        pattern: tooltip_pattern,
    }],
};
