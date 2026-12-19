use rune::{Direction, El, Tx, col, el};
use rune_ui_behaviors::testing::{
    ExpectedHandle, ExpectedOrientation, ExpectedPane, Pattern, SplitterPattern,
};
use rune_ui_behaviors::{HandleView, Splitter, SplitterState, lens};
use ui_behaviors::splitter::Panel;
use ui_behaviors::{LayoutDirection, Orientation, Splitter as Model};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

const HANDLE_THICKNESS_POINTS: f32 = 8.0;

#[derive(Clone, Copy)]
struct Pane {
    name: &'static str,
    initial: f64,
    min: f64,
    max: f64,
    collapsed: Option<f64>,
}

#[derive(Clone, Copy)]
pub struct Config {
    panes: &'static [Pane],
    handles: &'static [&'static str],
    vertical: bool,
    rtl: bool,
    size_points: (f32, f32),
}

const EDITOR: Config = Config {
    panes: &[
        Pane {
            name: "Files",
            initial: 25.0,
            min: 15.0,
            max: 100.0,
            collapsed: Some(0.0),
        },
        Pane {
            name: "Editor",
            initial: 45.0,
            min: 30.0,
            max: 100.0,
            collapsed: None,
        },
        Pane {
            name: "Preview",
            initial: 30.0,
            min: 0.0,
            max: 40.0,
            collapsed: None,
        },
    ],
    handles: &["Resize files", "Resize editor"],
    vertical: false,
    rtl: false,
    size_points: (616.0, 200.0),
};

const STACKED: Config = Config {
    panes: &[
        Pane {
            name: "Inbox",
            initial: 40.0,
            min: 20.0,
            max: 100.0,
            collapsed: Some(0.0),
        },
        Pane {
            name: "Message",
            initial: 60.0,
            min: 20.0,
            max: 100.0,
            collapsed: None,
        },
    ],
    handles: &["Resize inbox"],
    vertical: true,
    rtl: false,
    size_points: (320.0, 268.0),
};

pub struct SplitterStory {
    config: Config,
    split: SplitterState,
    changes: usize,
    commits: usize,
    slot: Slot,
}

staged!(SplitterStory);

fn model(c: &Config) -> SplitterState {
    let panels = c.panes.iter().map(|p| {
        let panel = Panel::new(p.min, p.max).expect("finite bounds");
        match p.collapsed {
            Some(size) => panel.collapsible(size).expect("a finite size"),
            None => panel,
        }
    });
    let orientation = if c.vertical {
        Orientation::Vertical
    } else {
        Orientation::Horizontal
    };
    let model = Model::new(panels, c.panes.iter().map(|p| p.initial))
        .expect("a size per pane")
        .with_orientation(orientation);
    SplitterState::new(model)
}

fn with(config: Config) -> SplitterStory {
    SplitterStory {
        split: model(&config),
        config,
        changes: 0,
        commits: 0,
        slot: Slot::default(),
    }
}

fn dir(c: &Config) -> LayoutDirection {
    if c.rtl {
        LayoutDirection::RightToLeft
    } else {
        LayoutDirection::LeftToRight
    }
}

fn percent(v: f64) -> String {
    format!("{v:.0} percent")
}

fn handle(p: Pal, h: &HandleView) -> El {
    let ink = if h.disabled {
        p.faint
    } else if h.active {
        p.accent
    } else {
        p.line
    };
    let base = el().center().focus_ring(2.0, 0.0, p.accent).hover(p.hover);
    match h.orientation {
        Orientation::Horizontal => base
            .w(HANDLE_THICKNESS_POINTS)
            .child(el().w(2.0).h_full().fill(ink)),
        Orientation::Vertical => base
            .h(HANDLE_THICKNESS_POINTS)
            .child(el().h(2.0).w_full().fill(ink)),
    }
}

fn splitter(p: Pal) -> Splitter<SplitterStory> {
    Splitter::new("split", lens!(SplitterStory => split))
        .handle(move |_, h| handle(p, h))
        .handle_label(|s, h| s.config.handles[h.index].to_owned())
        .value_text(|_, h| percent(h.value))
        .on_change(|s: &mut SplitterStory, _, _: &mut Tx| s.changes += 1)
        .on_commit(|s: &mut SplitterStory, _, _: &mut Tx| s.commits += 1)
}

/// A pane's look. Its words sit in a padded box inside it, so a pane that collapses to nothing
/// keeps no padding.
fn pane(p: Pal, name: &str, size: f64) -> El {
    el().fill(p.surface)
        .outline(1.0, 0.0, p.line)
        .clip_rounded(look::RADIUS)
        .label(name.to_owned())
        .child(
            col()
                .padding(10.0)
                .gap(4.0)
                .child(look::label(p, name))
                .child(look::caption(p, &percent(size))),
        )
}

fn view(s: &SplitterStory, cx: &mut rune::Cx<SplitterStory>) -> El {
    let p = look::pal(cx);
    let c = &s.config;
    let sizes = s.split.model().sizes();
    let panes = c
        .panes
        .iter()
        .zip(sizes)
        .map(|(pane_spec, &size)| pane(p, pane_spec.name, size))
        .collect();
    let widget = splitter(p)
        .view(s, cx, dir(c), panes)
        .size(c.size_points.0, c.size_points.1);
    let note = "Arrows move the focused handle by one percent, Shift with an arrow by ten. Home and End go as far as the panes allow, and Enter or a double-click collapses Files or Inbox and restores it. A double-click on any other handle puts it back where it started.";
    let page = look::page(p, "Splitter", note)
        .child(look::stop::<SplitterStory>(p, "before", "Before"))
        .child(widget)
        .child(look::stop::<SplitterStory>(p, "after", "After"))
        .child(
            look::readouts()
                .child(look::readout(p, "changes", "Changes", s.changes))
                .child(look::readout(p, "commits", "Commits", s.commits)),
        );
    if c.rtl {
        page.dir(Direction::Rtl)
    } else {
        page.dir(Direction::Ltr)
    }
}

fn pattern(s: &SplitterStory) -> Pattern {
    let c = &s.config;
    Pattern::Splitter(Box::new(SplitterPattern {
        before_key: "before".into(),
        after_key: "after".into(),
        panes: c
            .panes
            .iter()
            .enumerate()
            .map(|(i, p)| ExpectedPane {
                key: format!("split/panel/{i}"),
                initial: p.initial,
                min: p.min,
                max: p.max,
                collapsed: p.collapsed,
            })
            .collect(),
        handles: c
            .handles
            .iter()
            .enumerate()
            .map(|(i, &name)| ExpectedHandle {
                key: format!("split/handle/{i}"),
                name: name.into(),
            })
            .collect(),
        step: 1.0,
        large_step: 10.0,
        orientation: if c.vertical {
            ExpectedOrientation::Vertical
        } else {
            ExpectedOrientation::Horizontal
        },
        rtl: c.rtl,
        disabled: false,
        value_text: percent,
        changes_key: "changes".into(),
        commits_key: "commits".into(),
    }))
}

const SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to the Files handle"),
    Step::key(Press::Right, "Right widens Files by one percent"),
    Step::key(Press::Right, "Shift Right widens it by ten").shift(),
    Step::key(Press::Home, "Home collapses Files"),
    Step::key(Press::Enter, "Enter restores Files"),
    Step::key(Press::Tab, "Tab to the Editor handle"),
    Step::key(Press::End, "End grows the editor as far as it goes"),
    Step::key(Press::Tab, "Tab leaves"),
];

const RIGHT_TO_LEFT: &[Step] = &[
    Step::key(Press::Tab, "Tab to the Files handle"),
    Step::key(Press::Left, "Left widens Files, right to left"),
    Step::key(Press::Right, "Right narrows it"),
    Step::key(Press::Enter, "Enter collapses Files"),
    Step::key(Press::Enter, "Enter restores it"),
    Step::key(Press::Tab, "Tab to the Editor handle"),
];

const STACKED_SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to the handle"),
    Step::key(Press::Down, "Down grows the inbox"),
    Step::key(Press::Up, "Up shrinks it back"),
    Step::key(Press::Enter, "Enter collapses the inbox"),
    Step::key(Press::Enter, "Enter restores it"),
    Step::key(Press::Tab, "Tab leaves"),
];

pub static DEF: Def<SplitterStory> = Def {
    path: "Layout/Splitter",
    init: || with(EDITOR),
    view,
    poll: None,
    size: (720.0, 560.0),
    widget: "split",
    variants: &[
        Variant {
            name: "Editor",
            apply: |_| {},
            start: "before",
            script: SCRIPT,
            pattern: Some(pattern),
        },
        Variant {
            name: "Right to left",
            apply: |s| {
                *s = with(Config {
                    rtl: true,
                    ..EDITOR
                })
            },
            start: "before",
            script: RIGHT_TO_LEFT,
            pattern: Some(pattern),
        },
        Variant {
            name: "Stacked",
            apply: |s| *s = with(STACKED),
            start: "before",
            script: STACKED_SCRIPT,
            pattern: Some(pattern),
        },
    ],
};
