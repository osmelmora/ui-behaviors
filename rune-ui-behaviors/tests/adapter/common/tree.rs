use std::borrow::Cow;
use std::cell::Cell;
use std::collections::HashMap;

use rune::rune_json::Value;
use rune::{Cx, El, Env, KeyEvent, Runtime, Tx, col, el, text};
use rune_ui_behaviors::{RowHeight, Tree, TreeState, lens};
use ui_behaviors::tree::{Kind, LoadRequest, Outline};
use ui_behaviors::{LayoutDirection, Tree as Pure};

use super::drive::{FRAME, find, states};

pub const ROW: f32 = 20.0;

#[derive(Clone, Debug)]
pub struct Node {
    pub parent: Option<String>,
    pub children: Vec<String>,
    pub disabled: bool,
    pub kind: Kind,
}

#[derive(Debug, Default)]
pub struct Files {
    pub roots: Vec<String>,
    pub nodes: HashMap<String, Node>,
    pub children_calls: Cell<usize>,
    pub other_calls: Cell<usize>,
}

fn bump(c: &Cell<usize>) {
    c.set(c.get() + 1);
}

impl Outline for Files {
    type Key = String;

    fn children(&self, parent: Option<&String>) -> &[String] {
        bump(&self.children_calls);
        match parent {
            None => &self.roots,
            Some(key) => self.nodes.get(key).map_or(&[], |n| &n.children),
        }
    }

    fn parent(&self, key: &String) -> Option<String> {
        bump(&self.other_calls);
        self.nodes.get(key)?.parent.clone()
    }

    fn label(&self, key: &String) -> Cow<'_, str> {
        bump(&self.other_calls);
        Cow::Owned(key.clone())
    }

    fn disabled(&self, key: &String) -> bool {
        bump(&self.other_calls);
        self.nodes.get(key).is_some_and(|n| n.disabled)
    }

    fn kind(&self, key: &String) -> Kind {
        bump(&self.other_calls);
        self.nodes.get(key).map_or(Kind::Leaf, |n| n.kind)
    }
}

impl Files {
    pub fn add(&mut self, parent: Option<&str>, key: &str, kind: Kind) {
        match parent {
            None => self.roots.push(key.to_owned()),
            Some(p) => self.nodes.get_mut(p).unwrap().children.push(key.to_owned()),
        }
        self.nodes.insert(
            key.to_owned(),
            Node {
                parent: parent.map(str::to_owned),
                children: Vec::new(),
                disabled: false,
                kind,
            },
        );
    }

    pub fn list(&mut self, key: &str, children: &[String]) {
        for child in children {
            self.add(Some(key), child, Kind::Leaf);
        }
        self.nodes.get_mut(key).unwrap().kind = Kind::Branch;
    }

    pub fn calls(&self) -> usize {
        self.children_calls.get() + self.other_calls.get()
    }

    pub fn reset(&self) {
        self.children_calls.set(0);
        self.other_calls.set(0);
    }
}

const DISABLED: char = '!';
const EXPANDED: char = '+';
const UNLOADED: char = '?';

pub struct Parsed {
    pub files: Files,
    pub expanded: Vec<String>,
}

pub fn parse(spec: &str) -> Parsed {
    let mut files = Files::default();
    let mut expanded = Vec::new();
    let mut path: Vec<String> = Vec::new();
    for line in spec.lines().filter(|l| !l.trim().is_empty()) {
        let depth = (line.len() - line.trim_start().len()) / 2;
        let mut name = line.trim();
        let disabled = name.starts_with(DISABLED);
        name = name.trim_start_matches(DISABLED);
        let mark = name
            .chars()
            .last()
            .filter(|c| [EXPANDED, UNLOADED].contains(c));
        if mark.is_some() {
            name = &name[..name.len() - 1];
        }
        path.truncate(depth);
        let parent = path.last().cloned();
        files.add(parent.as_deref(), name, Kind::Leaf);
        if let Some(p) = &parent {
            files.nodes.get_mut(p).unwrap().kind = Kind::Branch;
        }
        let node = files.nodes.get_mut(name).unwrap();
        node.disabled = disabled;
        match mark {
            Some(EXPANDED) => expanded.push(name.to_owned()),
            Some(UNLOADED) => node.kind = Kind::Unloaded,
            _ => {}
        }
        path.push(name.to_owned());
    }
    Parsed { files, expanded }
}

#[derive(Clone, Copy, Debug)]
pub struct Config {
    pub loader: bool,
    pub says_disclosure: bool,
    pub dir: LayoutDirection,
    pub rows_in_view: usize,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            loader: true,
            says_disclosure: true,
            dir: LayoutDirection::LeftToRight,
            rows_in_view: 20,
        }
    }
}

pub struct App {
    pub files: Files,
    pub sidebar: TreeState<String>,
    pub cfg: Config,
    pub loads: Vec<LoadRequest<String>>,
    pub actions: Vec<String>,
    pub installs: usize,
    pub passed_keys: Vec<String>,
    pub default_presses: usize,
}

pub fn sidebar(cfg: Config) -> Tree<App, Files> {
    let tree = Tree::new(
        "sidebar",
        lens!(App => files, sidebar),
        RowHeight::fixed(ROW).unwrap(),
    )
    .row(|_, r| {
        let chevron = match r.disclosure.expanded() {
            Some(true) => "v",
            Some(false) => ">",
            None => " ",
        };
        rune::row()
            .pl(12.0 * (r.level - 1) as f32)
            .child(
                r.indicator(
                    el().key(format!("chevron/{}", r.key))
                        .size(16.0, 16.0)
                        .child(text(chevron)),
                ),
            )
            .child(text(r.label.to_string()))
    })
    .on_action(|s: &mut App, key, _| s.actions.push(key))
    .announce_disclosure(cfg.says_disclosure);
    if cfg.loader {
        tree.on_load(|s: &mut App, load, _| s.loads.push(load))
    } else {
        tree
    }
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let host = col().size(240.0, ROW * s.cfg.rows_in_view as f32);
    let tree = sidebar(s.cfg).view(s, cx, host, "Files", s.cfg.dir);
    col().children([
        el().key("before").focusable(true).size(40.0, 20.0),
        col()
            .on_key(|s: &mut App, ev: &KeyEvent, _: &mut Tx| {
                s.passed_keys.push(format!("{:?}", ev.key));
                false
            })
            .child(tree),
        el().key("after").focusable(true).size(40.0, 20.0),
        el().key("default")
            .default_button()
            .size(40.0, 20.0)
            .on_press(|s: &mut App| s.default_presses += 1),
    ])
}

pub fn app(spec: &str, tree: Pure<String>, cfg: Config) -> Runtime<App> {
    let Parsed { files, expanded } = parse(spec);
    let state = App {
        files,
        sidebar: tree.with_expanded(expanded).into(),
        cfg,
        loads: Vec::new(),
        actions: Vec::new(),
        installs: 0,
        passed_keys: Vec::new(),
        default_presses: 0,
    };
    let mut rt = Runtime::new(state, view, (320.0, 600.0), Env::default());
    rt.poll = Some(|s: &mut App, now, tx: &mut Tx| sidebar(s.cfg).poll(s, now, tx));
    rt.frame(0.0);
    rt.frame(FRAME);
    rt
}

pub fn complete(rt: &mut Runtime<App>, key: &str, children: Option<&[&str]>) -> bool {
    let load = rt
        .state
        .loads
        .iter()
        .rev()
        .find(|l| l.key == key)
        .unwrap_or_else(|| panic!("no load of {key}"))
        .clone();
    let result: Result<Vec<String>, ()> = children
        .map(|c| c.iter().map(|x| (*x).to_owned()).collect())
        .ok_or(());
    let mut took = false;
    rt.update(|s, tx| {
        took = sidebar(s.cfg).complete_load(
            s,
            load.id,
            result,
            |s: &mut App, key: &String, children: Vec<String>| {
                s.installs += 1;
                s.files.list(key, &children);
            },
            tx,
        );
    });
    rt.frame(FRAME);
    rt.frame(FRAME);
    took
}

pub fn tree_node<S: 'static>(rt: &Runtime<S>) -> Value {
    find(&rt.accessibility_json(), "sidebar")
        .expect("the tree")
        .clone()
}

pub fn row_name(key: &str) -> &str {
    key.strip_prefix("sidebar/row/")
        .or_else(|| key.strip_prefix("sidebar/active/"))
        .unwrap_or(key)
}

pub fn active_descendant<S: 'static>(rt: &Runtime<S>) -> String {
    let tree = tree_node(rt);
    row_name(tree["activeDescendant"].as_str().unwrap_or("")).to_owned()
}

pub fn rows<S: 'static>(rt: &Runtime<S>) -> Vec<String> {
    let tree = tree_node(rt);
    tree["children"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|n| {
            if n["role"] != "tree-item" {
                return format!("[{}]", n["role"].as_str().unwrap_or("-"));
            }
            let st = states(n);
            let level = n["level"].as_u64().unwrap_or(0) as usize;
            let mark = if st.contains(&"expanded") {
                "+"
            } else if st.contains(&"collapsed") {
                "-"
            } else {
                ""
            };
            format!(
                "{}{mark}{}{}{}",
                "  ".repeat(level.saturating_sub(1)),
                if st.contains(&"disabled") { "!" } else { "" },
                n["name"].as_str().unwrap_or(""),
                if st.contains(&"selected") { "*" } else { "" },
            )
        })
        .collect()
}
