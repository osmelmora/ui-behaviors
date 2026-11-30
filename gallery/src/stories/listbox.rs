//! Lists/Native listbox and Lists/Virtual listbox: the same fruit, every row mounted with real
//! focus on it, or one Tab stop over virtual rows with an active descendant. Each also shows
//! the fruit in groups under headers, with separators between them.

use rune::{Cx, El, Tx, col, row};
use rune_ui_behaviors::testing::{
    ExpectedEdge, ExpectedOption, FocusModel, ListboxPattern, Pattern, TypeaheadStep,
};
use rune_ui_behaviors::{
    NativeListbox, NativeState, RowHeight, RowView, VirtualListbox, VirtualState, lens,
};
use ui_behaviors::{Item, Listbox, RowKind};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

pub struct Fruit {
    name: &'static str,
    enabled: bool,
    kind: RowKind,
}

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
    fn row_kind(&self) -> RowKind {
        self.kind
    }
}

const FRUIT: [(&str, bool); 8] = [
    ("Apple", true),
    ("Apricot", false),
    ("Banana", true),
    ("Blueberry", true),
    ("Cherry", true),
    ("Grape", true),
    ("Lemon", true),
    ("Mango", true),
];

/// Rows the list shows at once.
const SHOWN: f32 = 4.0;

/// Pome fruit and berries under headers, and Banana in no group after them. The separators
/// are drawn and never read.
const GROUPED: [(&str, bool, RowKind); 9] = [
    ("Pome fruit", true, RowKind::GroupHeader),
    ("Apple", true, RowKind::Choice),
    ("Quince", true, RowKind::Choice),
    ("Pear", false, RowKind::Choice),
    ("line", true, RowKind::Separator),
    ("Berries", true, RowKind::GroupHeader),
    ("Blueberry", true, RowKind::Choice),
    ("rule", true, RowKind::Separator),
    ("Banana", true, RowKind::Choice),
];

fn fruit() -> Vec<Fruit> {
    FRUIT
        .map(|(name, enabled)| Fruit {
            name,
            enabled,
            kind: RowKind::Choice,
        })
        .into()
}

fn grouped() -> Vec<Fruit> {
    GROUPED
        .map(|(name, enabled, kind)| Fruit {
            name,
            enabled,
            kind,
        })
        .into()
}

/// The options of `rows`, each in the group of the header above it, up to a separator.
fn options(rows: &[Fruit]) -> Vec<ExpectedOption> {
    let mut group = None;
    let mut options = Vec::new();
    for row in rows {
        match row.kind {
            RowKind::GroupHeader => group = Some(row.name.to_owned()),
            RowKind::Separator => group = None,
            RowKind::Choice => options.push(ExpectedOption {
                name: row.name.into(),
                enabled: row.enabled,
                group: group.clone(),
            }),
        }
    }
    options
}

fn host(p: Pal) -> El {
    col()
        .w(240.0)
        .h(SHOWN * look::ROW + 8.0)
        .padding(4.0)
        .radius(look::RADIUS)
        .fill(p.surface)
        .outline(1.0, 0.0, p.line)
        .focus_ring(2.0, 2.0, p.accent)
}

fn page<S: 'static>(p: Pal, title: &str, note: &str, list: El) -> El {
    look::page(p, title, note)
        .child(row().child(look::stop::<S>(p, "before", "Before")))
        .child(list)
        .child(row().child(look::stop::<S>(p, "after", "After")))
}

fn typed(text: &str, after_pause: bool, expect: &str) -> TypeaheadStep {
    TypeaheadStep {
        text: text.into(),
        after_pause,
        expect: expect.into(),
    }
}

fn listbox(rows: &[Fruit], focus: FocusModel) -> ListboxPattern {
    ListboxPattern {
        listbox_key: "fruit".into(),
        before_key: "before".into(),
        after_key: "after".into(),
        name: "Fruit".into(),
        focus,
        edge: ExpectedEdge::Wrap,
        options: options(rows),
        virtual_rows: focus == FocusModel::ActiveDescendant,
        follows_focus: false,
        // A page is the rows shown less one.
        page_down_from_first_name: Some("Blueberry".into()),
        typeahead: vec![
            typed("b", false, "Banana"),
            typed("b", false, "Blueberry"),
            typed("c", true, "Cherry"),
            typed("b", false, "Cherry"),
            typed("b", true, "Banana"),
            typed("l", false, "Blueberry"),
            typed("a", true, "Apple"),
        ],
    }
}

fn pattern(rows: &[Fruit], focus: FocusModel) -> Pattern {
    Pattern::SingleListbox(listbox(rows, focus))
}

/// Typeahead passes over the headers: "Berries" starts like two options, and "p" finds
/// nothing, since Pear is disabled and "Pome fruit" is a header.
fn grouped_pattern(rows: &[Fruit], focus: FocusModel) -> Pattern {
    Pattern::SingleListbox(ListboxPattern {
        // The rows shown less one from Apple lands past the disabled Pear and the line on
        // Quince. Rune core pages a native listbox by its own geometry, which the check skips.
        page_down_from_first_name: match focus {
            FocusModel::ActiveDescendant => Some("Quince".into()),
            FocusModel::RovingItems => None,
        },
        typeahead: vec![
            typed("b", false, "Blueberry"),
            typed("b", false, "Banana"),
            typed("p", true, "Banana"),
            typed("q", true, "Quince"),
            typed("a", true, "Apple"),
        ],
        ..listbox(rows, focus)
    })
}

const SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab into the list"),
    Step::key(Press::Down, "Down skips the disabled Apricot"),
    Step::key(Press::Down, "Next row"),
    Step::key(Press::Text("c"), "Typing c goes to Cherry"),
    Step::key(Press::Space, "Space selects it"),
    Step::key(Press::End, "End goes to the last row"),
    Step::key(Press::Down, "Down wraps to the first"),
    Step::key(Press::Enter, "Enter selects it instead"),
    Step::key(Press::Tab, "Tab leaves: one Tab stop"),
];

const FROM_A_SELECTION: &[Step] = &[
    Step::key(Press::Tab, "Tab enters on the selected row"),
    Step::key(Press::Up, "Up skips the disabled Apricot"),
    Step::key(Press::Tab, "Tab leaves"),
    Step::key(Press::Tab, "Shift Tab comes back to the selected row").shift(),
];

const GROUPED_SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab into the list, on Apple under Pome fruit"),
    Step::key(Press::Down, "Down to Quince"),
    Step::key(
        Press::Down,
        "Down skips the disabled Pear, the line and the Berries header",
    ),
    Step::key(
        Press::Text("b"),
        "Typing b goes to Banana, never to Berries",
    ),
    Step::key(Press::Space, "Space selects it"),
    Step::key(
        Press::Down,
        "Down wraps past the Pome fruit header to Apple",
    ),
    Step::key(Press::Up, "Up wraps back to Banana"),
    Step::key(Press::Tab, "Tab leaves: one Tab stop"),
];

const MULTIPLE: &[Step] = &[
    Step::key(Press::Tab, "Tab into the list"),
    Step::key(Press::Space, "Space selects Apple"),
    Step::key(Press::Down, "Down skips the disabled Apricot"),
    Step::key(Press::Down, "Shift Down selects a range").shift(),
    Step::key(Press::Text("a"), "Command A selects every row").cmd(),
    Step::key(Press::Space, "Space unselects Blueberry"),
];

pub struct NativeStory {
    rows: Vec<Fruit>,
    state: NativeState<&'static str>,
    slot: Slot,
}

staged!(NativeStory);

fn native(p: Pal) -> NativeListbox<NativeStory, Vec<Fruit>> {
    NativeListbox::new("fruit", lens!(NativeStory => rows, state)).row(
        move |_, r: &RowView<'_, &'static str>| {
            // Rune draws no ring on a listbox's rows: the fill shows which one has keyboard focus.
            look::any_row(p, r.kind, &r.label, r.selected, false, r.disabled)
                .focus_fill(look::highlight(p))
        },
    )
}

fn native_view(s: &NativeStory, cx: &mut Cx<NativeStory>) -> El {
    let p = look::pal(cx);
    let list = native(p).view(s, cx, host(p), "Fruit");
    page::<NativeStory>(
        p,
        "Native listbox",
        "Every row is mounted and Rune's own focus group owns the keys: arrows wrap, typing selects by name, Space and Enter select.",
        list,
    )
}

pub static NATIVE: Def<NativeStory> = Def {
    path: "Lists/Native listbox",
    init: || NativeStory {
        rows: fruit(),
        state: NativeState::single(None, false),
        slot: Slot::default(),
    },
    view: native_view,
    poll: None,
    size: (520.0, 420.0),
    widget: "fruit",
    variants: &[
        Variant {
            name: "Single",
            apply: |_| {},
            start: "before",
            script: SCRIPT,
            pattern: Some(|s| pattern(&s.rows, FocusModel::RovingItems)),
        },
        Variant {
            name: "Banana selected",
            apply: |s| s.state = NativeState::single(Some("Banana"), false),
            start: "before",
            script: FROM_A_SELECTION,
            pattern: Some(|s| pattern(&s.rows, FocusModel::RovingItems)),
        },
        Variant {
            name: "Grouped",
            apply: |s| s.rows = grouped(),
            start: "before",
            script: GROUPED_SCRIPT,
            pattern: Some(|s| grouped_pattern(&s.rows, FocusModel::RovingItems)),
        },
    ],
};

pub struct VirtualStory {
    rows: Vec<Fruit>,
    state: VirtualState<&'static str>,
    slot: Slot,
}

staged!(VirtualStory);

fn virtualized(p: Pal) -> VirtualListbox<VirtualStory, Vec<Fruit>> {
    VirtualListbox::new(
        "fruit",
        lens!(VirtualStory => rows, state),
        RowHeight::fixed(look::ROW).expect("a row height"),
    )
    .row(move |_, r: &RowView<'_, &'static str>| {
        look::any_row(p, r.kind, &r.label, r.selected, r.active, r.disabled)
    })
}

fn virtual_view(s: &VirtualStory, cx: &mut Cx<VirtualStory>) -> El {
    let p = look::pal(cx);
    let list = virtualized(p).view(s, cx, host(p), "Fruit");
    page::<VirtualStory>(
        p,
        "Virtual listbox",
        "One Tab stop over virtual rows. The ring marks the active row, read as the listbox's active descendant.",
        list,
    )
}

fn virtual_poll(s: &mut VirtualStory, now: f64, tx: &mut Tx) -> bool {
    VirtualListbox::<VirtualStory, Vec<Fruit>>::new(
        "fruit",
        lens!(VirtualStory => rows, state),
        RowHeight::fixed(look::ROW).expect("a row height"),
    )
    .poll(s, now, tx)
}

pub static VIRTUAL: Def<VirtualStory> = Def {
    path: "Lists/Virtual listbox",
    init: || VirtualStory {
        rows: fruit(),
        state: Listbox::single(false).into(),
        slot: Slot::default(),
    },
    view: virtual_view,
    poll: Some(virtual_poll),
    size: (520.0, 420.0),
    widget: "fruit",
    variants: &[
        Variant {
            name: "Single",
            apply: |_| {},
            start: "before",
            script: SCRIPT,
            pattern: Some(|s| pattern(&s.rows, FocusModel::ActiveDescendant)),
        },
        Variant {
            name: "Multiple",
            apply: |s| s.state = Listbox::multi(false).into(),
            start: "before",
            script: MULTIPLE,
            pattern: Some(|s| {
                Pattern::MultiListbox(listbox(&s.rows, FocusModel::ActiveDescendant))
            }),
        },
        Variant {
            name: "Grouped",
            apply: |s| s.rows = grouped(),
            start: "before",
            script: GROUPED_SCRIPT,
            pattern: Some(|s| grouped_pattern(&s.rows, FocusModel::ActiveDescendant)),
        },
    ],
};
