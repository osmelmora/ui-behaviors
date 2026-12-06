use rune::{Cx, Direction, El, Tx, col, el, row, text};
use rune_ui_behaviors::testing::{ExpectedTreeReorderRow, Pattern, TreeReorderPattern};
use rune_ui_behaviors::{TreeReorder, TreeReorderRowView, TreeReorderState, lens};
use ui_behaviors::tree_reorder::NestedItem;
use ui_behaviors::{Item, LayoutDirection};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

#[derive(Clone, Copy)]
pub struct Page {
    name: &'static str,
    depth: usize,
    locked: bool,
    folded: bool,
}

impl Item for Page {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.name
    }
    fn label(&self) -> &str {
        self.name
    }
    fn disabled(&self) -> bool {
        self.locked
    }
}

impl NestedItem for Page {
    fn depth(&self) -> usize {
        self.depth
    }
    fn collapsed(&self) -> bool {
        self.folded
    }
}

pub struct TreeReorderStory {
    pages: Vec<Page>,
    state: TreeReorderState<&'static str>,
    dir: LayoutDirection,
    refuse: bool,
    slot: Slot,
}

staged!(TreeReorderStory);

const NAME: &str = "Pages";
const INDENT: f32 = 20.0;
const MAX_DEPTH: usize = 1;

const fn page(name: &'static str, depth: usize) -> Page {
    Page {
        name,
        depth,
        locked: false,
        folded: false,
    }
}

const PAGES: [Page; 9] = [
    page("Inbox", 0),
    page("Guides", 0),
    page("Install", 1),
    Page {
        locked: true,
        ..page("Forms", 1)
    },
    Page {
        folded: true,
        ..page("Reference", 0)
    },
    page("Hooks", 1),
    page("Changelog", 0),
    page("Releases", 1),
    page("Archive", 0),
];

fn model() -> ui_behaviors::TreeReorder<&'static str> {
    ui_behaviors::TreeReorder::new()
        .with_indent(f64::from(INDENT))
        .with_max_depth(MAX_DEPTH)
}

fn init() -> TreeReorderStory {
    TreeReorderStory {
        pages: PAGES.into(),
        state: TreeReorderState::new(model()),
        dir: LayoutDirection::LeftToRight,
        refuse: false,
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

fn chevron(p: Pal, key: &'static str, open: Option<bool>) -> El {
    let mark = match open {
        Some(true) => "▾",
        Some(false) => "▸",
        None => "",
    };
    let chevron = el()
        .size(16.0, 22.0)
        .center()
        .a11y_hidden()
        .child(text(mark).font(look::SMALL).color(p.muted));
    match open {
        Some(_) => chevron.on_press(move |s: &mut TreeReorderStory| {
            if let Some(page) = s.pages.iter_mut().find(|page| page.name == key) {
                page.folded = !page.folded;
            }
        }),
        None => chevron,
    }
}

fn look(p: Pal, view: &TreeReorderRowView<'_, &'static str>, handle: El) -> El {
    let ink = if view.disabled { p.faint } else { p.text };
    let fill = match (view.preview, view.moving) {
        (false, true) => p.accent_soft,
        _ => p.surface,
    };
    let card = row()
        .w(240.0)
        .h(look::CONTROL + 4.0)
        .pl(6.0 + INDENT * view.level.saturating_sub(1) as f32)
        .pr(6.0)
        .gap(6.0)
        .center_y()
        .radius(look::RADIUS)
        .fill(fill)
        .outline(1.0, 0.0, if view.preview { p.accent } else { p.line })
        .child(chevron(p, view.key, view.expanded))
        .child(handle)
        .child(text(view.label.to_string()).font(look::BODY).color(ink));
    match (view.dragging, view.disabled) {
        (true, _) => card.opacity(0.5),
        (false, true) => card.child(text("Locked").font(look::SMALL).color(p.muted)),
        (false, false) => card,
    }
}

fn pages(p: Pal) -> TreeReorder<TreeReorderStory, Vec<Page>> {
    TreeReorder::new("pages", lens!(TreeReorderStory => pages, state))
        .row(move |_, view, handle| look(p, view, handle))
        .handle(move |_, _| grip(p))
        .on_move(|s: &mut TreeReorderStory, commit, _: &mut Tx| {
            if s.refuse {
                return false;
            }
            let old = std::mem::take(&mut s.pages);
            for moved in &commit.rows {
                if let Some(was) = old.iter().find(|page| page.name == moved.key) {
                    s.pages.push(Page {
                        depth: moved.depth,
                        ..*was
                    });
                }
            }
            true
        })
}

fn outline(s: &TreeReorderStory) -> String {
    let lines: Vec<String> = (s.pages.iter())
        .map(|page| format!("{}{}", "  ".repeat(page.depth), page.name))
        .collect();
    lines.join("\n")
}

fn view(s: &TreeReorderStory, cx: &mut Cx<TreeReorderStory>) -> El {
    let p = look::pal(cx);
    let tree = pages(p).view(s, cx, NAME, s.dir).gap(4.0);
    let dir = match s.dir {
        LayoutDirection::LeftToRight => Direction::Ltr,
        LayoutDirection::RightToLeft => Direction::Rtl,
    };
    let refuse = match s.refuse {
        true => "Take drops",
        false => "Refuse drops",
    };
    let refuse = look::button(p, refuse)
        .key("refuse")
        .role("button")
        .label(refuse)
        .on_press(|s: &mut TreeReorderStory| s.refuse = !s.refuse);
    let outline = outline(s);
    look::page(
        p,
        "Tree reorder",
        "Each page's handle picks it up with Space or Enter, with the pages under it. Up and \
         Down move it, Right takes it in a level and Left out one, Space or Enter drops it, and \
         Escape puts it back. Drag a handle up or down, and sideways to change its level. Pages \
         go two levels deep at most, Forms is locked, and the arrow by Reference opens it.",
    )
    .dir(dir)
    .child(row().child(look::stop::<TreeReorderStory>(p, "before", "Before")))
    .child(row().child(tree))
    .child(row().child(look::stop::<TreeReorderStory>(p, "after", "After")))
    .child(row().child(refuse))
    .child(
        look::readouts().child(
            row()
                .gap(4.0)
                .child(text("Pages").font(look::SMALL).color(p.muted))
                .child(
                    el().key("outline")
                        .role("status")
                        .label(outline.clone())
                        .child(text(outline).font(look::SMALL_STRONG).color(p.text)),
                ),
        ),
    )
}

fn pattern(s: &TreeReorderStory) -> Pattern {
    Pattern::TreeReorder(Box::new(TreeReorderPattern {
        tree_key: "pages".into(),
        name: NAME.into(),
        before_key: "before".into(),
        after_key: "after".into(),
        rows: PAGES
            .iter()
            .map(|page| ExpectedTreeReorderRow {
                key: format!("pages/row/{}", page.name),
                name: page.name.into(),
                handle_key: format!("pages/handle/{}", page.name),
                handle_name: format!("Reorder {}", page.name),
                depth: page.depth,
                enabled: !page.locked,
                collapsed: page.folded,
            })
            .collect(),
        max_depth: Some(MAX_DEPTH),
        indent: INDENT,
        rtl: s.dir == LayoutDirection::RightToLeft,
        outline_key: "outline".into(),
        refuse_key: "refuse".into(),
        preview_key: "pages/preview".into(),
    }))
}

const PAGES_SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab onto Inbox's handle"),
    Step::key(Press::Space, "Space picks Inbox up"),
    Step::key(Press::Down, "Down takes it into Guides"),
    Step::key(Press::Down, "Down again, past Install"),
    Step::key(Press::Down, "Down past the locked Forms, out of Guides"),
    Step::key(Press::Right, "Right takes it in a level, into Guides"),
    Step::key(
        Press::Right,
        "Right again moves nothing: two levels at most",
    ),
    Step::key(Press::Space, "Space drops it last in Guides"),
    Step::key(Press::Space, "Space picks it up again"),
    Step::key(Press::Left, "Left takes it out a level"),
    Step::key(Press::Escape, "Escape puts it back"),
];

const RIGHT_TO_LEFT: &[Step] = &[
    Step::key(Press::Tab, "Tab onto Inbox's handle"),
    Step::key(Press::Space, "Space picks Inbox up"),
    Step::key(Press::End, "End moves it last"),
    Step::key(Press::Left, "Left takes it in a level, right to left"),
    Step::key(Press::Right, "Right takes it out again"),
    Step::key(Press::Enter, "Enter drops it"),
];

pub static DEF: Def<TreeReorderStory> = Def {
    path: "Lists/Tree reorder",
    init,
    view,
    poll: None,
    size: (1100.0, 560.0),
    widget: "pages",
    variants: &[
        Variant {
            name: "Pages",
            apply: |_| {},
            start: "before",
            script: PAGES_SCRIPT,
            pattern: Some(pattern),
        },
        Variant {
            name: "Right to left",
            apply: |s| s.dir = LayoutDirection::RightToLeft,
            start: "before",
            script: RIGHT_TO_LEFT,
            pattern: Some(pattern),
        },
    ],
};
