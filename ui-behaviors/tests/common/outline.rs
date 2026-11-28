use std::borrow::Cow;
use std::cell::Cell;
use std::collections::HashMap;

use ui_behaviors::tree::{Disclosure, Kind, Outline, Rows};

#[derive(Clone, Debug)]
pub struct Node {
    pub parent: Option<String>,
    pub children: Vec<String>,
    pub disabled: bool,
    pub kind: Kind,
}

#[derive(Debug, Default)]
pub struct Calls {
    pub children: Cell<usize>,
    pub parent: Cell<usize>,
    pub kind: Cell<usize>,
    pub disabled: Cell<usize>,
    pub label: Cell<usize>,
}

impl Calls {
    pub fn total(&self) -> usize {
        self.children.get()
            + self.parent.get()
            + self.kind.get()
            + self.disabled.get()
            + self.label.get()
    }

    pub fn reset(&self) {
        for c in [
            &self.children,
            &self.parent,
            &self.kind,
            &self.disabled,
            &self.label,
        ] {
            c.set(0);
        }
    }
}

#[derive(Debug, Default)]
pub struct Files {
    pub roots: Vec<String>,
    pub nodes: HashMap<String, Node>,
    pub calls: Calls,
}

fn bump(c: &Cell<usize>) {
    c.set(c.get() + 1);
}

impl Outline for Files {
    type Key = String;

    fn children(&self, parent: Option<&String>) -> &[String] {
        bump(&self.calls.children);
        match parent {
            None => &self.roots,
            Some(key) => self.nodes.get(key).map_or(&[], |n| &n.children),
        }
    }

    fn parent(&self, key: &String) -> Option<String> {
        bump(&self.calls.parent);
        self.nodes.get(key)?.parent.clone()
    }

    fn label(&self, key: &String) -> Cow<'_, str> {
        bump(&self.calls.label);
        Cow::Owned(key.clone())
    }

    fn disabled(&self, key: &String) -> bool {
        bump(&self.calls.disabled);
        self.nodes.get(key).is_some_and(|n| n.disabled)
    }

    fn kind(&self, key: &String) -> Kind {
        bump(&self.calls.kind);
        self.nodes.get(key).map_or(Kind::Leaf, |n| n.kind)
    }
}

const DISABLED: char = '!';
const EXPANDED: char = '+';
const UNLOADED: char = '?';
const EMPTY_BRANCH: char = '/';

pub struct Parsed {
    pub files: Files,
    pub expanded: Vec<String>,
}

pub fn parse(spec: &str) -> Parsed {
    let mut files = Files::default();
    let mut expanded = Vec::new();
    let mut path: Vec<String> = Vec::new();
    let mut marks: Vec<(String, char)> = Vec::new();
    for line in spec.lines().filter(|l| !l.trim().is_empty()) {
        let depth = (line.len() - line.trim_start().len()) / 2;
        let mut name = line.trim();
        let disabled = name.starts_with(DISABLED);
        name = name.trim_start_matches(DISABLED);
        let mark = name
            .chars()
            .last()
            .filter(|c| [EXPANDED, UNLOADED, EMPTY_BRANCH].contains(c));
        if let Some(m) = mark {
            name = &name[..name.len() - 1];
            marks.push((name.to_owned(), m));
        }
        path.truncate(depth);
        let parent = path.last().cloned();
        match &parent {
            None => files.roots.push(name.to_owned()),
            Some(p) => files
                .nodes
                .get_mut(p)
                .unwrap()
                .children
                .push(name.to_owned()),
        }
        files.nodes.insert(
            name.to_owned(),
            Node {
                parent,
                children: Vec::new(),
                disabled,
                kind: Kind::Leaf,
            },
        );
        path.push(name.to_owned());
    }
    let keys: Vec<String> = files.nodes.keys().cloned().collect();
    for key in keys {
        let node = files.nodes.get_mut(&key).unwrap();
        if !node.children.is_empty() {
            node.kind = Kind::Branch;
        }
    }
    for (name, mark) in marks {
        let node = files.nodes.get_mut(&name).unwrap();
        match mark {
            EXPANDED => expanded.push(name),
            UNLOADED => node.kind = Kind::Unloaded,
            _ => node.kind = Kind::Branch,
        }
    }
    Parsed { files, expanded }
}

impl Files {
    fn forget(&mut self, key: &str) {
        if let Some(node) = self.nodes.remove(key) {
            for child in node.children {
                self.forget(&child);
            }
        }
    }

    pub fn remove(&mut self, key: &str) {
        let parent = self.nodes.get(key).and_then(|n| n.parent.clone());
        let siblings = match &parent {
            None => &mut self.roots,
            Some(p) => &mut self.nodes.get_mut(p).unwrap().children,
        };
        siblings.retain(|k| k != key);
        self.forget(key);
    }

    pub fn list(&mut self, key: &str, children: &[&str]) {
        for child in children {
            self.nodes.insert(
                (*child).to_owned(),
                Node {
                    parent: Some(key.to_owned()),
                    children: Vec::new(),
                    disabled: false,
                    kind: Kind::Leaf,
                },
            );
        }
        let node = self.nodes.get_mut(key).unwrap();
        node.children = children.iter().map(|c| (*c).to_owned()).collect();
        node.kind = Kind::Branch;
    }

    pub fn unload(&mut self, key: &str) {
        let children = std::mem::take(&mut self.nodes.get_mut(key).unwrap().children);
        for child in children {
            self.forget(&child);
        }
        self.nodes.get_mut(key).unwrap().kind = Kind::Unloaded;
    }

    pub fn disable(&mut self, key: &str, disabled: bool) {
        self.nodes.get_mut(key).unwrap().disabled = disabled;
    }
}

pub fn shown(rows: &Rows<String>) -> Vec<String> {
    rows.iter()
        .enumerate()
        .map(|(i, row)| {
            let mark = match row.disclosure() {
                Disclosure::Leaf => "",
                Disclosure::Expanded => "+",
                Disclosure::Collapsed => "-",
                Disclosure::Loading => "~",
                Disclosure::Failed => "x",
            };
            format!(
                "{}{mark}{}{}{}{}",
                "  ".repeat(row.level() as usize - 1),
                if row.disabled() { "!" } else { "" },
                row.key(),
                if row.selected() { "*" } else { "" },
                if rows.active() == Some(i) { " <" } else { "" },
            )
        })
        .collect()
}

pub fn keys(rows: &Rows<String>) -> Vec<&str> {
    rows.iter().map(|row| row.key().as_str()).collect()
}
