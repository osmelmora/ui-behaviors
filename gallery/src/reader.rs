//! The reader column: what a screen reader gets from each story. Its reports are made one at a
//! time on `rune::task`, never in a view, poll or handler, and every word in them comes from
//! Rune's accessibility tree or from `check_pattern`.

use std::any::Any;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use rune::rune_json::Value;
use rune::{Color, Cx, El, Runtime, col, row, text};
use rune_ui_behaviors::testing::{
    MissingSemantics, PatternError, PatternReport, UnsupportedProperty,
};

use crate::look::{self, Pal, SMALL, SMALL_STRONG};
use crate::script::{LEAD, Step};
use crate::story::Entry;

/// What `check_pattern` said, or how it stopped.
#[derive(Debug)]
pub enum Verdict {
    Checked(Result<PatternReport, PatternError>),
    /// This variant has no WAI-ARIA APG pattern to check.
    NoPattern,
    /// The check panicked, with these words.
    Stopped(String),
}

/// One variant's report: the pattern verdict and the reader transcript of its script.
#[derive(Debug)]
pub struct Report {
    pub verdict: Verdict,
    /// The start, then one line per step.
    pub lines: Vec<Line>,
    /// The replay panicked, with these words.
    pub replay_stopped: Option<String>,
}

/// What a reader got after one step.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// The key, as a keycap reads, empty for the start.
    pub caps: String,
    pub label: &'static str,
    /// The node a reader is on: the focused one, or its active descendant.
    pub heard: Option<Heard>,
    /// What the window's announcer said since the last line.
    pub said: Option<String>,
}

/// One node, as Rune's tree describes it.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Heard {
    pub role: String,
    /// What a reader calls the role in its place, as an area's "2D slider".
    pub role_description: Option<String>,
    pub key: Option<String>,
    pub name: Option<String>,
    pub value: Option<String>,
    /// Its description, where a tooltip's words land.
    pub description: Option<String>,
    /// Selected, checked, expanded and disabled, in Rune's words.
    pub states: Vec<String>,
    /// What it is the current one of, as `page` on the link to the page shown, or `true`.
    pub current: Option<String>,
    /// Its position, and the set size it or its parent carries.
    pub position: Option<(u64, Option<u64>)>,
    pub level: Option<u64>,
    /// The focused node's role when this is its active descendant.
    pub within: Option<String>,
}

const FRAME: f64 = 1.0 / 60.0;

#[derive(Clone, Copy)]
struct Job {
    entry: &'static dyn Entry,
    variant: usize,
}

impl Job {
    fn key(self) -> (&'static str, usize) {
        (self.entry.path(), self.variant)
    }
}

#[derive(Default)]
struct Reader {
    reports: HashMap<(&'static str, usize), Arc<Report>>,
    waiting: VecDeque<Job>,
    running: Option<(&'static str, usize)>,
    stored: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl Reader {
    fn made_or_running(&self, job: Job) -> bool {
        self.reports.contains_key(&job.key()) || self.running == Some(job.key())
    }
}

fn reader() -> MutexGuard<'static, Reader> {
    static READER: OnceLock<Mutex<Reader>> = OnceLock::new();
    READER
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// Starts the reader, once per process. Natively it reports on every story's every variant, in
/// the playground's order. On the web it reports only on the variants that [`want`] asks for.
pub fn start() {
    start_with(None, || {});
}

/// [`start`], reporting first on the story that `first` names (its path, name or slug), and
/// calling `stored` after each report it stores. A window passes its app's wake there.
pub fn start_with(first: Option<&str>, stored: impl Fn() + Send + Sync + 'static) {
    {
        let mut r = reader();
        if r.stored.is_some() {
            return;
        }
        r.stored = Some(Arc::new(stored));
        // On the web a report blocks the page while it is made, so there each one waits until
        // its story's variant is shown and asks for it with `want`.
        if !cfg!(target_arch = "wasm32") {
            // The opened story first, then every story's first variant, then every second one,
            // and so on. A slow variant, such as the ten thousand row tree, then holds back only
            // variants after it.
            let mut work: Vec<Job> = crate::stories::all()
                .into_iter()
                .flat_map(|entry| {
                    (0..entry.variant_names().len()).map(move |variant| Job { entry, variant })
                })
                .collect();
            work.sort_by_key(|j| (!first.is_some_and(|f| names(j.entry.path(), f)), j.variant));
            for job in work {
                if !r.made_or_running(job) && !r.waiting.iter().any(|j| j.key() == job.key()) {
                    r.waiting.push_back(job);
                }
            }
        }
    }
    start_next();
}

/// Makes the report on `entry`'s `variant` next, unless it is stored or being made.
pub fn want(entry: &'static dyn Entry, variant: usize) {
    let job = Job { entry, variant };
    {
        let mut r = reader();
        if r.made_or_running(job) {
            return;
        }
        r.waiting.retain(|j| j.key() != job.key());
        r.waiting.push_front(job);
    }
    start_next();
}

fn start_next() {
    let job = {
        let mut r = reader();
        if r.running.is_some() {
            return;
        }
        let Some(job) = r.waiting.pop_front() else {
            return;
        };
        r.running = Some(job.key());
        job
    };
    rune::task::spawn("gallery-reader", move || {
        let report = Arc::new(job.entry.report(job.variant));
        let stored = {
            let mut r = reader();
            r.reports.insert(job.key(), report);
            r.running = None;
            r.stored.clone()
        };
        if let Some(stored) = stored {
            stored();
        }
        start_next();
    })
    .expect("the reader's task starts");
}

/// Whether `name` names the story at `path`, as `--playground` does: its path, its name or
/// its slug.
pub fn names(path: &str, name: &str) -> bool {
    path == name || path.rsplit('/').next() == Some(name) || rune::playground::slug(path) == name
}

/// Waits up to `limit` for every report on the story `name` names.
pub fn wait_story(name: &str, limit: Duration) -> bool {
    let until = Instant::now() + limit;
    crate::stories::all()
        .iter()
        .filter(|e| names(e.path(), name))
        .all(|e| {
            (0..e.variant_names().len()).all(|v| {
                wait(e.path(), v, until.saturating_duration_since(Instant::now())).is_some()
            })
        })
}

/// The report on a story's variant, once the reader has made it.
pub fn report(path: &str, variant: usize) -> Option<Arc<Report>> {
    reader()
        .reports
        .iter()
        .find(|((p, v), _)| *p == path && *v == variant)
        .map(|(_, r)| r.clone())
}

/// Waits up to `limit` for a report.
pub fn wait(path: &str, variant: usize, limit: Duration) -> Option<Arc<Report>> {
    let until = Instant::now() + limit;
    loop {
        if let Some(r) = report(path, variant) {
            return Some(r);
        }
        if Instant::now() > until {
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Waits up to `limit` for every report; true when they're all in.
pub fn wait_all(limit: Duration) -> bool {
    let until = Instant::now() + limit;
    crate::stories::all().iter().all(|e| {
        (0..e.variant_names().len())
            .all(|v| wait(e.path(), v, until.saturating_duration_since(Instant::now())).is_some())
    })
}

pub(crate) fn panic_words(panic: &Box<dyn Any + Send>) -> String {
    panic
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).to_owned()))
        .unwrap_or_default()
}

fn run<P: 'static>(rt: &mut Runtime<P>, secs: f64) {
    for _ in 0..(secs / FRAME).round() as usize {
        rt.frame(FRAME);
    }
}

/// Replays `script` from `start` as the stage's R does, reading the tree after each step.
pub(crate) fn replay<P: 'static>(
    rt: &mut Runtime<P>,
    start: &'static str,
    script: &[Step],
) -> Vec<Line> {
    rt.update(move |_, tx| tx.focus(start, true));
    run(rt, LEAD);
    let tree = rt.accessibility_json();
    let mut said = announcer(&tree);
    let mut lines = vec![Line {
        caps: String::new(),
        label: "Start",
        heard: heard(&tree),
        said: None,
    }];
    for step in script {
        rt.key(step.event());
        run(rt, step.hold);
        let tree = rt.accessibility_json();
        let now = announcer(&tree);
        let new = (now != said)
            .then(|| now.trim_end_matches('\u{200B}').to_owned())
            .filter(|s| !s.is_empty());
        said = now;
        lines.push(Line {
            caps: step.caps(),
            label: step.label,
            heard: heard(&tree),
            said: new,
        });
    }
    lines
}

fn states(n: &Value) -> Vec<&str> {
    n["states"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

/// Every node with its parent, depth first.
fn walk<'t>(
    n: &'t Value,
    parent: Option<&'t Value>,
    out: &mut Vec<(&'t Value, Option<&'t Value>)>,
) {
    out.push((n, parent));
    for c in n["children"].as_array().into_iter().flatten() {
        walk(c, Some(n), out);
    }
}

/// The words of the window's announcer: the root's keyless `status` node.
fn announcer(tree: &Value) -> String {
    tree["children"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|n| n["role"] == "status" && n.get("key").is_none())
        .and_then(|n| n["name"].as_str())
        .unwrap_or_default()
        .to_owned()
}

/// What a reader is on: the focused node, or the active descendant it names.
fn heard(tree: &Value) -> Option<Heard> {
    let mut all = Vec::new();
    walk(tree, None, &mut all);
    let &(focused, parent) = all.iter().find(|(n, _)| states(n).contains(&"focused"))?;
    let active = focused["activeDescendant"]
        .as_str()
        .and_then(|k| all.iter().find(|(n, _)| n["key"] == k).copied());
    let (node, parent, within) = match active {
        Some((n, p)) => (n, p, focused["role"].as_str().map(str::to_owned)),
        None => (focused, parent, None),
    };
    let text = |v: &Value| v.as_str().map(str::to_owned);
    let value = text(&node["value"])
        .filter(|v| !v.is_empty())
        .or_else(|| node["range"][0].as_f64().map(|x| format!("{x}")));
    let shown = [
        "selected",
        "checked",
        "unchecked",
        "mixed",
        "expanded",
        "collapsed",
        "disabled",
        "busy",
    ];
    let set = node["setSize"]
        .as_u64()
        .or_else(|| parent.and_then(|p| p["setSize"].as_u64()));
    Some(Heard {
        role: node["role"].as_str().unwrap_or_default().replace('-', " "),
        role_description: text(&node["roleDescription"]),
        key: text(&node["key"]),
        name: text(&node["name"]),
        value,
        description: text(&node["description"]),
        states: states(node)
            .into_iter()
            .filter(|s| shown.contains(s))
            .map(str::to_owned)
            .collect(),
        current: text(&node["current"]),
        position: node["position"].as_u64().map(|k| (k, set)),
        level: node["level"].as_u64(),
        within: within.map(|r| r.replace('-', " ")),
    })
}

impl Heard {
    /// The node as one line: role (or the words a reader says in its place), name, value,
    /// states, what it is the current one of, position and level.
    pub fn words(&self) -> String {
        let role = self.role_description.as_ref().unwrap_or(&self.role);
        let mut parts = vec![role.clone()];
        if let Some(name) = &self.name {
            parts.push(format!("“{name}”"));
        }
        if let Some(value) = &self.value {
            parts.push(format!("value {value}"));
        }
        if let Some(description) = &self.description {
            parts.push(format!("described as “{description}”"));
        }
        parts.extend(self.states.iter().cloned());
        match self.current.as_deref() {
            Some("true") => parts.push("current".to_owned()),
            Some(of) => parts.push(format!("current {of}")),
            None => {}
        }
        match self.position {
            Some((k, Some(n))) => parts.push(format!("{k} of {n}")),
            Some((k, None)) => parts.push(format!("position {k}")),
            None => {}
        }
        if let Some(level) = self.level {
            parts.push(format!("level {level}"));
        }
        if let Some(within) = &self.within {
            parts.push(format!("in the {within}"));
        }
        parts.join(" · ")
    }
}

/// A missing kind of property, in plain words.
pub fn what(semantics: MissingSemantics) -> &'static str {
    match semantics {
        MissingSemantics::TooltipReadOnce => "whether a reader reads the tooltip once",
        // A kind a newer ui-behaviors reports, which this gallery has no words for yet.
        _ => "a property the adapters don't expose",
    }
}

/// One missing property, in plain words: what, where and what the pattern expected.
pub fn plain(u: &UnsupportedProperty) -> String {
    let on = u
        .node_key
        .as_deref()
        .map(|k| format!(" (on {k})"))
        .unwrap_or_default();
    format!("{}{on}, expected {}", what(u.semantics), u.expected)
}

/// The missing properties, one line per kind: a kind met once reads in full, a kind met on
/// many elements gives their count and the first.
fn grouped(unsupported: &[UnsupportedProperty]) -> Vec<String> {
    let mut kinds: Vec<MissingSemantics> = Vec::new();
    for u in unsupported {
        if !kinds.contains(&u.semantics) {
            kinds.push(u.semantics);
        }
    }
    kinds
        .into_iter()
        .map(|kind| {
            let all: Vec<&UnsupportedProperty> =
                unsupported.iter().filter(|u| u.semantics == kind).collect();
            match all.as_slice() {
                [one] => plain(one),
                [first, ..] => format!(
                    "{}, on {} elements, the first {} expecting {}",
                    what(kind),
                    all.len(),
                    first.node_key.as_deref().unwrap_or("the pattern"),
                    first.expected
                ),
                [] => String::new(),
            }
        })
        .collect()
}

fn small(words: impl Into<String>, color: Color) -> El {
    text(words.into()).font(SMALL).color(color).wrap()
}

fn heading(p: Pal, words: &str) -> El {
    text(words.to_owned()).font(SMALL_STRONG).color(p.muted)
}

fn verdict(p: Pal, verdict: &Verdict) -> El {
    let ok = p.accent;
    let bad = rune::oklch(0.58, 0.19, 27.0);
    match verdict {
        Verdict::Checked(Ok(report)) => {
            col().child(small(format!("{} checks passed", report.assertions), ok))
        }
        Verdict::Checked(Err(PatternError::UnsupportedSemantics(report))) => col()
            .gap(4.0)
            .child(small(format!("{} checks passed", report.assertions), ok))
            .child(small("The tree doesn't say:", p.muted))
            .children(
                grouped(&report.unsupported)
                    .into_iter()
                    .map(|line| small(format!("• {line}"), p.text)),
            ),
        Verdict::Checked(Err(PatternError::Assertion {
            step,
            expected,
            observed,
        })) => col()
            .gap(4.0)
            .child(small(format!("Failed: {step}"), bad))
            .child(small(format!("expected {expected}"), p.text))
            .child(small(format!("observed {observed}"), p.text)),
        Verdict::Checked(Err(PatternError::DidNotSettle { step })) => {
            col().child(small(format!("The tree kept changing after: {step}"), bad))
        }
        Verdict::Checked(Err(error)) => col().child(small(format!("Failed: {error:?}"), bad)),
        Verdict::NoPattern => col().child(small("No WAI-ARIA pattern", p.muted)),
        Verdict::Stopped(words) => col().child(small(format!("The check stopped: {words}"), bad)),
    }
}

fn line(p: Pal, l: &Line) -> El {
    let head = row()
        .gap(6.0)
        .w_full()
        .child(
            text(if l.caps.is_empty() {
                "·".to_owned()
            } else {
                l.caps.clone()
            })
            .font(SMALL_STRONG)
            .color(p.accent)
            .w(46.0),
        )
        .child(text(l.label).font(SMALL).color(p.muted));
    let heard = l
        .heard
        .as_ref()
        .map_or("nothing focused".to_owned(), Heard::words);
    col()
        .w_full()
        .gap(2.0)
        .child(head)
        .child(col().w_full().pl(52.0).child(small(heard, p.text)))
        .children(l.said.as_ref().map(|s| {
            row()
                .w_full()
                .pl(52.0)
                .child(small(format!("announced “{s}”"), p.accent))
        }))
}

/// The side column for a story's variant.
pub fn column<S: 'static>(path: &str, variant: usize, cx: &mut Cx<S>) -> El {
    let p = look::pal(cx);
    let body = match report(path, variant) {
        None => col().child(small("Checking…", p.muted)),
        Some(r) => col()
            .w_full()
            .gap(10.0)
            .child(heading(p, "PATTERN CHECK"))
            .child(verdict(p, &r.verdict))
            .child(heading(p, "SCREEN READER · a headless replay of R"))
            .children(
                r.replay_stopped
                    .as_ref()
                    .map(|w| small(format!("The replay stopped: {w}"), p.muted)),
            )
            .children(r.lines.iter().map(|l| line(p, l))),
    };
    col()
        .key("reader")
        .w_full()
        .gap(8.0)
        .px(12.0)
        .py(10.0)
        .child(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::Env;

    fn view(_: &(), cx: &mut Cx<()>) -> El {
        let p = look::pal(cx);
        col().child(verdict(p, &Verdict::NoPattern))
    }

    #[test]
    fn a_role_description_reads_for_the_role_and_current_reads_with_the_states() {
        let focused = |mut node: Value| {
            node["states"] = rune::rune_json::json!(["focused"]);
            heard(&rune::rune_json::json!({ "role": "window", "children": [node] }))
                .map(|h| h.words())
        };
        let thumb = rune::rune_json::json!({
            "role": "slider", "roleDescription": "2D slider", "name": "Mix", "value": "X 30%"
        });
        assert_eq!(
            focused(thumb).as_deref(),
            Some("2D slider · “Mix” · value X 30%")
        );
        let link = rune::rune_json::json!({ "role": "link", "name": "Pricing", "current": "page" });
        assert_eq!(
            focused(link).as_deref(),
            Some("link · “Pricing” · current page")
        );
        let item =
            rune::rune_json::json!({ "role": "button", "name": "Active", "current": "true" });
        assert_eq!(
            focused(item).as_deref(),
            Some("button · “Active” · current")
        );
    }

    #[test]
    fn no_pattern_verdict_renders_plain_label() {
        let mut rt = Runtime::new((), view, (360.0, 120.0), Env::default());
        rt.frame(0.0);
        let tree = rt.accessibility_json();
        let mut nodes = Vec::new();
        walk(&tree, None, &mut nodes);
        assert!(
            nodes
                .iter()
                .any(|(n, _)| n["name"].as_str() == Some("No WAI-ARIA pattern")),
            "expected No WAI-ARIA pattern in tree: {tree:#}"
        );
    }
}
