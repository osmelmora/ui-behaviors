use std::borrow::Cow;
use std::cell::Cell;
use std::collections::HashMap;
use std::time::Duration;

use rune::{Color, Cx, Direction, El, KeyEvent, Tx, col, el, row, text};
use rune_ui_behaviors::testing::{
    AppCollapse, CheckboxMarks, CheckboxTreePattern, ExpectedTreeItem, ExpectedTreeSelection,
    LazyBranch, Pattern, TreePattern,
};
use rune_ui_behaviors::{RowHeight, Tree, TreeRowView, TreeState, lens};
use ui_behaviors::tree::{Disclosure, Input, Kind, LoadRequest, Outline};
use ui_behaviors::{Coverage, LayoutDirection, Tree as Pure};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

/// The outline, one row a line: two spaces a level, `!` disabled, `+` expanded at first, `?`
/// children that load when it opens.
const FILES: &str = "
Documents
  Budget.xlsx
  Notes.txt
  !Private.txt
Photos
  Holidays
    Beach.jpg
    Snow.jpg
  Portrait.jpg
Music+
  Jazz+
    Blue in green
    So what
  Classical
    Clair de lune
!Archive
  Old.zip
Shared drive?
Readme.md
";

/// What the shared drive lists once it loads.
const SHARED: [&str; 2] = ["Plan.pdf", "Roadmap.pdf"];
const LAZY: &str = "Shared drive";
/// The branch the app's Collapse button closes.
const COLLAPSES: &str = "Music";
/// How long the shared drive takes to answer on its own.
const LOAD_SECS: f64 = 0.8;
/// Rows the tree shows at once: every row the outline can show, lazy files included.
const ROWS_SHOWN: f32 = 21.0;
/// A row's height, shorter than other lists' so the whole outline fits.
const ROW: f32 = 22.0;
const CHECKED_FOLDER: &str = "Jazz";
const CHECKED_DISABLED_FILE: &str = "Private.txt";
const CHECKED: [&str; 2] = [CHECKED_FOLDER, CHECKED_DISABLED_FILE];
const CHECK_MARK: &str = "✓";
const MIXED_MARK: &str = "−";

#[derive(Clone, Debug)]
struct Node {
    parent: Option<String>,
    children: Vec<String>,
    disabled: bool,
    kind: Kind,
}

#[derive(Debug, Default)]
pub struct Files {
    roots: Vec<String>,
    nodes: HashMap<String, Node>,
}

impl Outline for Files {
    type Key = String;
    fn children(&self, parent: Option<&String>) -> &[String] {
        match parent {
            None => &self.roots,
            Some(key) => self.nodes.get(key).map_or(&[], |n| &n.children),
        }
    }
    fn parent(&self, key: &String) -> Option<String> {
        self.nodes.get(key)?.parent.clone()
    }
    fn label(&self, key: &String) -> Cow<'_, str> {
        Cow::Owned(key.clone())
    }
    fn disabled(&self, key: &String) -> bool {
        self.nodes.get(key).is_some_and(|n| n.disabled)
    }
    fn kind(&self, key: &String) -> Kind {
        self.nodes.get(key).map_or(Kind::Leaf, |n| n.kind)
    }
}

impl Files {
    fn add(&mut self, parent: Option<&str>, key: &str) {
        match parent {
            None => self.roots.push(key.to_owned()),
            Some(p) => {
                let node = self.nodes.get_mut(p).expect("a parent");
                node.children.push(key.to_owned());
                node.kind = Kind::Branch;
            }
        }
        self.nodes.insert(
            key.to_owned(),
            Node {
                parent: parent.map(str::to_owned),
                children: Vec::new(),
                disabled: false,
                kind: Kind::Leaf,
            },
        );
    }

    /// Lists `children` under `key`, as a finished load does.
    fn list(&mut self, key: &str, children: &[String]) {
        for child in children {
            self.add(Some(key), child);
        }
    }

    /// The outline in `spec`, and the rows expanded at first.
    fn parse(spec: &str) -> (Files, Vec<String>) {
        let mut files = Files::default();
        let mut expanded = Vec::new();
        let mut path: Vec<String> = Vec::new();
        for line in spec.lines().filter(|l| !l.trim().is_empty()) {
            let depth = (line.len() - line.trim_start().len()) / 2;
            let mut name = line.trim();
            let disabled = name.starts_with('!');
            name = name.trim_start_matches('!');
            let mark = name.chars().last().filter(|c| ['+', '?'].contains(c));
            if mark.is_some() {
                name = &name[..name.len() - 1];
            }
            path.truncate(depth);
            files.add(path.last().map(String::as_str), name);
            let node = files.nodes.get_mut(name).expect("just added");
            node.disabled = disabled;
            match mark {
                Some('+') => expanded.push(name.to_owned()),
                Some('?') => node.kind = Kind::Unloaded,
                _ => {}
            }
            path.push(name.to_owned());
        }
        (files, expanded)
    }
}

pub struct TreeStory {
    files: Files,
    expanded: Vec<String>,
    sidebar: TreeState<String>,
    dir: LayoutDirection,
    multiple: bool,
    /// The load in flight, and when it started.
    pending: Option<(LoadRequest<String>, f64)>,
    loads: usize,
    actions: usize,
    app_keys: usize,
    /// The count the view last showed. A key the app's handler counts and lets through
    /// commits no new view, so the poll asks for one when the two differ.
    shown_keys: Cell<usize>,
    slot: Slot,
}

staged!(TreeStory);

fn with(tree: Pure<String>) -> TreeStory {
    let (files, expanded) = Files::parse(FILES);
    TreeStory {
        files,
        sidebar: tree.with_expanded(expanded.clone()).into(),
        expanded,
        dir: LayoutDirection::LeftToRight,
        multiple: false,
        pending: None,
        loads: 0,
        actions: 0,
        app_keys: 0,
        shown_keys: Cell::new(0),
        slot: Slot::default(),
    }
}

fn sidebar() -> Tree<TreeStory, Files> {
    Tree::new(
        "files",
        lens!(TreeStory => files, sidebar),
        RowHeight::fixed(ROW).expect("a row height"),
    )
    .on_load(|s: &mut TreeStory, load, tx: &mut Tx| {
        s.loads += 1;
        s.pending = Some((load, tx.clock()));
        tx.wake_after(Duration::from_secs_f64(LOAD_SECS));
    })
    .on_action(|s: &mut TreeStory, _, _: &mut Tx| s.actions += 1)
    .announce_disclosure(true)
}

fn row_look(p: Pal, rtl: bool, r: &TreeRowView<'_, String>) -> El {
    let chevron = match r.disclosure {
        Disclosure::Leaf => "",
        Disclosure::Collapsed | Disclosure::Failed if rtl => "◂",
        Disclosure::Collapsed | Disclosure::Failed => "▸",
        Disclosure::Expanded => "▾",
        Disclosure::Loading => "…",
    };
    let note = match r.disclosure {
        Disclosure::Loading => "loading",
        Disclosure::Failed => "couldn't load",
        _ => "",
    };
    let ink = if r.disabled { p.faint } else { p.text };
    let checkbox = r.checked.map(|state| {
        let mark = match state {
            Coverage::All => CHECK_MARK,
            Coverage::Partial => MIXED_MARK,
            Coverage::None => "",
        };
        r.checkbox(
            el().key(format!("box/{}", r.key))
                .w(14.0)
                .h(14.0)
                .center()
                .radius(3.0)
                .outline(1.0, 0.0, if r.disabled { p.faint } else { p.muted })
                .fill(if state == Coverage::None {
                    Color::TRANSPARENT
                } else if r.disabled {
                    p.faint
                } else {
                    p.accent
                })
                .child(text(mark).font(look::SMALL_STRONG).color(p.on_accent)),
        )
    });
    let indicator = r.indicator(
        el().key(format!("chevron/{}", r.key))
            .w(16.0)
            .h(16.0)
            .center()
            .child(text(chevron).font(look::SMALL).color(p.muted)),
    );
    let base = row()
        .w_full()
        .h(ROW)
        .pl(6.0 + 16.0 * (r.level - 1) as f32)
        .pr(6.0)
        .gap(4.0)
        .center_y()
        .radius(4.0)
        .fill(if r.selected {
            p.accent_soft
        } else {
            Color::TRANSPARENT
        })
        .press(p.press)
        .child(indicator)
        .children(checkbox)
        .child(text(r.label.to_string()).font(look::BODY).color(ink))
        .child(text(note).font(look::SMALL).color(p.muted));
    let base = if r.disabled {
        base
    } else {
        base.hover(p.hover)
    };
    if r.active {
        base.outline(2.0, -2.0, p.accent)
    } else {
        base
    }
}

/// Ends the load in flight: lists the shared drive's files, or says it failed.
fn end_load(s: &mut TreeStory, ok: bool, tx: &mut Tx) {
    let Some((load, _)) = s.pending.take() else {
        return;
    };
    let result: Result<Vec<String>, ()> = if ok {
        Ok(SHARED.map(str::to_owned).to_vec())
    } else {
        Err(())
    };
    sidebar().complete_load(
        s,
        load.id,
        result,
        |s: &mut TreeStory, key: &String, children: Vec<String>| s.files.list(key, &children),
        tx,
    );
}

/// Drops the shared drive's files, so it loads again.
fn unload(s: &mut TreeStory) {
    if let Some(node) = s.files.nodes.get_mut(LAZY) {
        node.kind = Kind::Unloaded;
        for child in std::mem::take(&mut node.children) {
            s.files.nodes.remove(&child);
        }
    }
}

fn poll(s: &mut TreeStory, now: f64, tx: &mut Tx) -> bool {
    let counted = s.app_keys != s.shown_keys.get();
    let tree = sidebar().poll(s, now, tx);
    let due = s
        .pending
        .as_ref()
        .is_some_and(|(_, at)| now >= at + LOAD_SECS);
    if due {
        end_load(s, true, tx);
    }
    counted || tree || due
}

fn button(p: Pal, key: &'static str, words: &str) -> El {
    look::button(p, words)
        .key(key)
        .role("button")
        .label(words.to_owned())
}

fn view(s: &TreeStory, cx: &mut Cx<TreeStory>) -> El {
    s.shown_keys.set(s.app_keys);
    let p = look::pal(cx);
    let rtl = s.dir == LayoutDirection::RightToLeft;
    let host = col()
        .w(300.0)
        .h(ROWS_SHOWN * ROW + 8.0)
        .padding(4.0)
        .radius(look::RADIUS)
        .fill(p.surface)
        .outline(1.0, 0.0, p.line)
        .focus_ring(2.0, 2.0, p.accent);
    let tree = sidebar()
        .row(move |_, r| row_look(p, rtl, r))
        .view(s, cx, host, "Files", s.dir);
    let controls = col()
        .gap(8.0)
        .child(
            button(p, "succeed", "Finish loading")
                .on_press_tx(|s: &mut TreeStory, tx: &mut Tx| end_load(s, true, tx)),
        )
        .child(
            button(p, "fail", "Fail loading")
                .on_press_tx(|s: &mut TreeStory, tx: &mut Tx| end_load(s, false, tx)),
        )
        .child(button(p, "unload", "Unload").on_press(unload))
        .child(button(p, "collapse", "Collapse Music").on_press_tx(
            |s: &mut TreeStory, tx: &mut Tx| {
                sidebar().apply(s, Input::Collapse(COLLAPSES.into()), tx);
            },
        ));
    let page = look::page(p, "Tree", "Arrows walk the visible rows, Right and Left open and close, typing jumps by name. The shared drive loads its files when it opens.")
        .child(row().child(look::stop::<TreeStory>(p, "before", "Before")))
        .child(
            row()
                .gap(24.0)
                .child(col().child(tree).on_key(|s: &mut TreeStory, _: &KeyEvent, _: &mut Tx| {
                    s.app_keys += 1;
                    false
                }))
                .child(
                    col()
                        .gap(12.0)
                        .child(row().child(look::stop::<TreeStory>(p, "after", "After")))
                        .child(controls)
                        .child(
                            col()
                                .gap(6.0)
                                .child(look::readout(p, "actions", "Actions", s.actions))
                                .child(look::readout(p, "loads", "Loads", s.loads))
                                .child(look::readout(p, "app-keys", "Keys that reached the app", s.app_keys)),
                        ),
                ),
        );
    if rtl {
        page.dir(Direction::Rtl)
    } else {
        page.dir(Direction::Ltr)
    }
}

fn items(files: &Files, expanded: &[String], names: &[String]) -> Vec<ExpectedTreeItem> {
    names
        .iter()
        .map(|name| {
            let node = &files.nodes[name];
            let item = match node.kind {
                Kind::Leaf => ExpectedTreeItem::leaf(name),
                Kind::Branch | Kind::Unloaded => ExpectedTreeItem::branch(
                    name,
                    expanded.contains(name),
                    items(files, expanded, &node.children),
                ),
            };
            if node.disabled { item.disabled() } else { item }
        })
        .collect()
}

fn pattern(s: &TreeStory) -> Pattern {
    let tree = tree_pattern(s);
    if s.sidebar.tree().has_checkboxes() {
        return Pattern::CheckboxTree(Box::new(CheckboxTreePattern {
            tree,
            checked: CHECKED.map(str::to_owned).to_vec(),
            checkbox_prefix: "box/".into(),
            marks: CheckboxMarks {
                checked: CHECK_MARK.into(),
                mixed: MIXED_MARK.into(),
                unchecked: String::new(),
            },
        }));
    }
    Pattern::Tree(Box::new(tree))
}

fn tree_pattern(s: &TreeStory) -> TreePattern {
    TreePattern {
        tree_key: "files".into(),
        name: "Files".into(),
        before_key: "before".into(),
        after_key: "after".into(),
        items: items(&s.files, &s.expanded, &s.files.roots),
        selection: if s.multiple {
            ExpectedTreeSelection::Multiple
        } else if !s.sidebar.tree().selects() {
            ExpectedTreeSelection::None
        } else {
            ExpectedTreeSelection::Single {
                follows_focus: false,
            }
        },
        rtl: s.dir == LayoutDirection::RightToLeft,
        expand_on_press: true,
        announces_disclosure: true,
        indicator_prefix: "chevron/".into(),
        lazy: Some(LazyBranch {
            name: LAZY.into(),
            succeed_key: "succeed".into(),
            fail_key: "fail".into(),
            loads_key: "loads".into(),
            unload_key: "unload".into(),
            children: SHARED.map(str::to_owned).to_vec(),
        }),
        app_collapse: Some(AppCollapse {
            button_key: "collapse".into(),
            collapses: COLLAPSES.into(),
        }),
        actions_key: "actions".into(),
        app_keys_key: "app-keys".into(),
    }
}

const SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab into the tree"),
    Step::key(Press::Right, "Right opens Documents"),
    Step::key(Press::Right, "Right steps into it"),
    Step::key(Press::Left, "Left goes back to its parent"),
    Step::key(Press::Left, "Left closes it"),
    Step::key(Press::End, "End goes to the last row"),
    Step::key(Press::Up, "Up to the shared drive"),
    Step::key(Press::Right, "Right starts loading it").hold(0.4),
    Step::key(Press::Right, "Right while it loads waits for it").hold(1.2),
    Step::key(Press::Text("r"), "Typing r jumps to Roadmap"),
    Step::key(Press::Enter, "Enter selects it"),
];

const MULTIPLE: &[Step] = &[
    Step::key(Press::Tab, "Tab into the tree"),
    Step::key(Press::Space, "Space selects Documents"),
    Step::key(Press::Down, "Down moves without selecting"),
    Step::key(Press::Down, "Shift Down extends the selection").shift(),
    Step::key(Press::Text("a"), "Command A toggles every row").cmd(),
];

const RIGHT_TO_LEFT: &[Step] = &[
    Step::key(Press::Tab, "Tab into the tree"),
    Step::key(Press::Left, "Left opens Documents, right to left"),
    Step::key(Press::Left, "Left steps into it"),
    Step::key(Press::Right, "Right goes back to its parent"),
    Step::key(Press::Right, "Right closes it"),
];

const CHECKBOXES: &[Step] = &[
    Step::key(Press::Tab, "Tab into the tree"),
    Step::key(Press::Space, "Space checks the rest of Documents"),
    Step::key(Press::Right, "Right opens Documents"),
    Step::key(Press::Down, "Down to Budget"),
    Step::key(Press::Space, "Space unchecks Budget, so Documents is mixed"),
    Step::key(Press::Left, "Left goes back to Documents"),
    Step::key(Press::Left, "Left closes it"),
    Step::key(Press::Down, "Down to Photos"),
    Step::key(Press::Space, "Space checks Photos and every file inside"),
    Step::key(Press::Down, "Down to Music, mixed"),
    Step::key(Press::Space, "Space checks all of Music"),
];

const THOUSANDS: &[Step] = &[
    Step::key(Press::Tab, "Tab into the tree"),
    Step::key(Press::End, "End goes to the last of the log files"),
    Step::key(Press::Up, "Up to the one before"),
    Step::key(Press::Left, "Left goes up to Server logs"),
    Step::key(Press::Left, "Left closes it, ten thousand rows fewer"),
    Step::key(Press::Home, "Home goes back to the first row"),
];

/// How many log files the large variant lists.
const LOGS: usize = 10_000;
const LOGS_BRANCH: &str = "Server logs";

/// Adds a top-level branch of ten thousand files, open.
fn add_logs(s: &mut TreeStory) {
    s.files.add(None, LOGS_BRANCH);
    let names: Vec<String> = (1..=LOGS).map(|i| format!("log {i:05}.txt")).collect();
    s.files.list(LOGS_BRANCH, &names);
    s.expanded.push(LOGS_BRANCH.to_owned());
    s.sidebar = Pure::single(false).with_expanded(s.expanded.clone()).into();
}

pub static DEF: Def<TreeStory> = Def {
    path: "Lists/Tree",
    init: || with(Pure::single(false)),
    view,
    poll: Some(poll),
    size: (720.0, 720.0),
    widget: "files",
    variants: &[
        Variant {
            name: "Single",
            apply: |_| {},
            start: "before",
            script: SCRIPT,
            pattern: Some(pattern),
        },
        Variant {
            name: "Multiple",
            apply: |s| {
                *s = with(Pure::multiple());
                s.multiple = true;
            },
            start: "before",
            script: MULTIPLE,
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
            name: "Checkboxes",
            apply: |s| *s = with(Pure::none().with_checkboxes(CHECKED.map(str::to_owned))),
            start: "before",
            script: CHECKBOXES,
            pattern: Some(pattern),
        },
        Variant {
            name: "Ten thousand rows",
            apply: add_logs,
            start: "before",
            script: THOUSANDS,
            pattern: Some(pattern),
        },
    ],
};
