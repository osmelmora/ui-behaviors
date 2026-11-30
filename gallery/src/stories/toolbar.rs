use rune::{Cx, Direction, El, KeyEvent, Tx, col, el, row, text};
use rune_ui_behaviors::testing::{
    ExpectedDisabledItems, ExpectedEdge, ExpectedOrientation, ExpectedToolbarItem, Pattern,
    ToolbarPattern,
};
use rune_ui_behaviors::{Toolbar, ToolbarRowView, lens};
use ui_behaviors::{Item, LayoutDirection, Orientation, RowKind};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

pub struct Tool {
    name: &'static str,
    kind: RowKind,
    enabled: bool,
}

impl Item for Tool {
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
    fn row_kind(&self) -> RowKind {
        self.kind
    }
}

pub struct ToolbarStory {
    tools: Vec<Tool>,
    state: ui_behaviors::Toolbar<&'static str>,
    orientation: Orientation,
    dir: LayoutDirection,
    presses: usize,
    pressed: &'static str,
    app_keys: usize,
    default_presses: usize,
    slot: Slot,
}

staged!(ToolbarStory);

const NAME: &str = "Formatting";

fn tool(name: &'static str, kind: RowKind, enabled: bool) -> Tool {
    Tool {
        name,
        kind,
        enabled,
    }
}

fn init() -> ToolbarStory {
    ToolbarStory {
        tools: vec![
            tool("Text style", RowKind::GroupHeader, true),
            tool("Bold", RowKind::Choice, true),
            tool("Italic", RowKind::Choice, true),
            tool("History", RowKind::GroupHeader, true),
            tool("Undo", RowKind::Choice, true),
            tool("Redo", RowKind::Choice, false),
            tool("line", RowKind::Separator, true),
            tool("Help", RowKind::Choice, true),
        ],
        state: ui_behaviors::Toolbar::new(),
        orientation: Orientation::Horizontal,
        dir: LayoutDirection::LeftToRight,
        presses: 0,
        pressed: "",
        app_keys: 0,
        default_presses: 0,
        slot: Slot::default(),
    }
}

fn configure(s: &mut ToolbarStory) {
    s.state = ui_behaviors::Toolbar::new().with_orientation(s.orientation);
}

fn look(p: Pal, row: &ToolbarRowView<'_, &'static str>) -> El {
    match (row.kind, row.orientation) {
        (RowKind::Choice, _) => {
            let ink = if row.disabled { p.faint } else { p.text };
            let button = rune::row()
                .h(look::CONTROL)
                .px(12.0)
                .center()
                .radius(look::RADIUS)
                .press(p.press)
                .focus_ring(2.0, 0.0, p.accent)
                .child(text(row.label.to_string()).font(look::BODY).color(ink));
            match row.disabled {
                true => button,
                false => button.hover(p.hover),
            }
        }
        (RowKind::GroupHeader, _) => el(),
        (RowKind::Separator, Orientation::Horizontal) => {
            el().w(1.0).h(look::CONTROL - 8.0).mx(6.0).fill(p.line)
        }
        (RowKind::Separator, Orientation::Vertical) => {
            el().h(1.0).w(look::CONTROL + 40.0).my(6.0).fill(p.line)
        }
    }
}

fn toolbar(p: Pal) -> Toolbar<ToolbarStory, Vec<Tool>> {
    Toolbar::new("toolbar", lens!(ToolbarStory => tools, state))
        .row(move |_, row| look(p, row))
        .on_press(|s: &mut ToolbarStory, key, _: &mut Tx| {
            s.presses += 1;
            s.pressed = key;
        })
}

fn view(s: &ToolbarStory, cx: &mut Cx<ToolbarStory>) -> El {
    let p = look::pal(cx);
    let bar = toolbar(p)
        .view(s, cx, NAME, s.dir)
        .gap(2.0)
        .padding(4.0)
        .radius(look::RADIUS + 2.0)
        .fill(p.surface)
        .outline(1.0, 0.0, p.line);
    let default = look::button(p, &format!("Default button, pressed {}", s.default_presses))
        .w(200.0)
        .key("default")
        .role("button")
        .label(s.default_presses.to_string())
        .default_button()
        .on_press(|s: &mut ToolbarStory| s.default_presses += 1);
    let dir = if s.dir == LayoutDirection::RightToLeft {
        Direction::Rtl
    } else {
        Direction::Ltr
    };
    let pressed = row()
        .gap(4.0)
        .center_y()
        .child(text("Pressed last").font(look::SMALL).color(p.muted))
        .child(
            el().key("pressed")
                .role("status")
                .label(s.pressed.to_owned())
                .w(60.0)
                .child(
                    text(s.pressed.to_owned())
                        .font(look::SMALL_STRONG)
                        .color(p.text),
                ),
        );
    look::page(
        p,
        "Toolbar",
        "One Tab stop. The arrows move between the items. Redo is disabled: it takes focus and never presses.",
    )
    .dir(dir)
    .child(row().child(look::stop::<ToolbarStory>(p, "before", "Before")))
    .child(row().child(bar))
    .child(row().child(look::stop::<ToolbarStory>(p, "after", "After")))
    .child(row().child(default))
    .child(
        col().gap(6.0).child(
            look::readouts()
                .child(look::readout(p, "presses", "Presses", s.presses))
                .child(pressed)
                .child(look::readout(
                    p,
                    "app-keys",
                    "Keys that reached the app",
                    s.app_keys,
                )),
        ),
    )
    .on_key(|s: &mut ToolbarStory, _: &KeyEvent, _: &mut Tx| {
        s.app_keys += 1;
        false
    })
}

fn pattern(s: &ToolbarStory) -> Pattern {
    let mut group = None;
    let mut items = Vec::new();
    for t in &s.tools {
        match t.kind {
            RowKind::GroupHeader => group = Some(t.name.to_owned()),
            RowKind::Separator => group = None,
            RowKind::Choice => items.push(ExpectedToolbarItem {
                name: t.name.into(),
                enabled: t.enabled,
                group: group.clone(),
            }),
        }
    }
    Pattern::Toolbar(Box::new(ToolbarPattern {
        toolbar_key: "toolbar".into(),
        name: NAME.into(),
        before_key: "before".into(),
        after_key: "after".into(),
        items,
        orientation: match s.orientation {
            Orientation::Horizontal => ExpectedOrientation::Horizontal,
            Orientation::Vertical => ExpectedOrientation::Vertical,
        },
        rtl: s.dir == LayoutDirection::RightToLeft,
        edge: ExpectedEdge::Wrap,
        disabled_items: ExpectedDisabledItems::Focusable,
        presses_key: "presses".into(),
        pressed_key: "pressed".into(),
        app_keys_key: "app-keys".into(),
        default_button_key: "default".into(),
    }))
}

const FORMATTING: &[Step] = &[
    Step::key(Press::Tab, "Tab onto the first item"),
    Step::key(Press::Right, "Italic"),
    Step::key(Press::Right, "Into History: Undo"),
    Step::key(Press::Right, "Redo, disabled: focus only"),
    Step::key(Press::Enter, "Enter on Redo does nothing"),
    Step::key(Press::Right, "Past the separator: Help"),
    Step::key(Press::Right, "Wraps to Bold"),
    Step::key(Press::Space, "Space presses Bold"),
    Step::key(Press::Tab, "Tab leaves the toolbar"),
    Step::key(Press::Tab, "Shift Tab comes back to Bold").shift(),
];

const RIGHT_TO_LEFT: &[Step] = &[
    Step::key(Press::Tab, "Tab onto the first item"),
    Step::key(Press::Left, "Left is next, right to left"),
    Step::key(Press::Right, "Right goes back"),
    Step::key(Press::End, "End goes to Help"),
    Step::key(Press::Enter, "Enter presses Help"),
];

const VERTICAL: &[Step] = &[
    Step::key(Press::Tab, "Tab onto the first item"),
    Step::key(Press::Down, "Down is next"),
    Step::key(Press::Right, "Right belongs to the app"),
    Step::key(Press::Up, "Up goes back"),
    Step::key(Press::End, "End goes to Help"),
];

pub static DEF: Def<ToolbarStory> = Def {
    path: "Navigation/Toolbar",
    init,
    view,
    poll: None,
    size: (640.0, 420.0),
    widget: "toolbar",
    variants: &[
        Variant {
            name: "Formatting",
            apply: configure,
            start: "before",
            script: FORMATTING,
            pattern: Some(pattern),
        },
        Variant {
            name: "Right to left",
            apply: |s| {
                s.dir = LayoutDirection::RightToLeft;
                configure(s);
            },
            start: "before",
            script: RIGHT_TO_LEFT,
            pattern: Some(pattern),
        },
        Variant {
            name: "Vertical",
            apply: |s| {
                s.orientation = Orientation::Vertical;
                configure(s);
            },
            start: "before",
            script: VERTICAL,
            pattern: Some(pattern),
        },
    ],
};
