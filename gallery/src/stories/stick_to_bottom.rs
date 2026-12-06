use rune::{Cx, El, Tx, col, row, text};
use rune_ui_behaviors::testing::{Pattern, StickToBottomPattern};
use rune_ui_behaviors::{StickToBottom, StickToBottomState, lens};
use ui_behaviors::stick_to_bottom::{Options, Status};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

const STEPS: [&str; 5] = [
    "Resolving packages",
    "Compiling",
    "Bundling",
    "Checking types",
    "Running tests",
];

const LINE: f32 = 22.0;

pub struct StickStory {
    lines: Vec<String>,
    added: usize,
    older: usize,
    threshold: f64,
    log: StickToBottomState,
    said: String,
    slot: Slot,
}

staged!(StickStory);

fn build_log(threshold: f64) -> StickStory {
    let mut story = StickStory {
        lines: Vec::new(),
        added: 0,
        older: 0,
        threshold,
        log: StickToBottomState::new(Options {
            threshold,
            initial: true,
        }),
        said: String::new(),
        slot: Slot::default(),
    };
    for _ in 0..24 {
        story.add_line();
    }
    story.said = said(story.log.status());
    story
}

fn said(status: Status) -> String {
    format!(
        "{}{}{}",
        if status.following {
            "Following"
        } else {
            "Not following"
        },
        if status.at_bottom { ", at the end" } else { "" },
        if status.unseen { ", new below" } else { "" },
    )
}

impl StickStory {
    fn add_line(&mut self) {
        self.added += 1;
        let n = self.added;
        self.lines
            .push(format!("{} ({n})", STEPS[(n - 1) % STEPS.len()]));
    }

    fn add_older(&mut self) {
        stick().prepend(self);
        let older = self.older;
        self.lines
            .splice(0..0, (1..=5).rev().map(|i| format!("Older {}", older + i)));
        self.older += 5;
    }

    fn drop_oldest(&mut self) {
        self.lines.drain(..self.lines.len().min(5));
    }
}

fn stick() -> StickToBottom<StickStory> {
    StickToBottom::new("build-log", lens!(StickStory => log))
        .on_change(|s: &mut StickStory, status, _: &mut Tx| s.said = said(status))
}

fn kit(p: Pal) -> StickToBottom<StickStory> {
    stick().jump(move |_, view| {
        let button = look::button(p, view.label).fill(p.accent_soft);
        match view.unseen {
            true => button.child(text("•".to_owned()).font(look::STRONG).color(p.accent)),
            false => button,
        }
    })
}

fn view(s: &StickStory, cx: &mut Cx<StickStory>) -> El {
    let p = look::pal(cx);
    let lines: Vec<El> = s
        .lines
        .iter()
        .map(|line| {
            text(line.clone())
                .key(line.clone())
                .font(look::BODY)
                .color(p.text)
                .w_full()
                .h(LINE)
        })
        .collect();
    let content = col().w_full().px(12.0).py(6.0).children(lines);
    let host = col()
        .w(360.0)
        .h(220.0)
        .radius(look::RADIUS)
        .fill(p.surface)
        .outline(1.0, 0.0, p.line)
        .focus_ring(2.0, 2.0, p.accent);
    let parts = kit(p).view(s, cx, host, content, "Build output", "Jump to latest");
    let controls = row()
        .gap(10.0)
        .child(
            look::stop::<StickStory>(p, "add", "Add line")
                .on_press(|s: &mut StickStory| s.add_line()),
        )
        .child(
            look::stop::<StickStory>(p, "older", "Load older")
                .on_press(|s: &mut StickStory| s.add_older()),
        )
        .child(
            look::stop::<StickStory>(p, "trim", "Drop oldest")
                .on_press(|s: &mut StickStory| s.drop_oldest()),
        )
        .child(
            look::stop::<StickStory>(p, "let-go", "Let go")
                .on_press_tx(|s: &mut StickStory, tx: &mut Tx| stick().release(s, tx)),
        );
    look::page(
        p,
        "Stick to bottom",
        "The log follows new lines while it shows its end. Scroll up, or press Up, Page Up or Home on it, to read: it lets go, and Jump to latest takes you back.",
    )
    .child(controls)
    .child(parts.log)
    .children(parts.jump)
    .child(look::caption(p, &s.said))
}

fn pattern(s: &StickStory) -> Pattern {
    Pattern::StickToBottom(Box::new(StickToBottomPattern {
        log_key: "build-log".into(),
        name: "Build output".into(),
        jump_key: "build-log/jump".into(),
        jump_name: "Jump to latest".into(),
        threshold: s.threshold as f32,
        before_key: "let-go".into(),
        append_key: "add".into(),
        older_key: "older".into(),
        trim_key: "trim".into(),
    }))
}

const SCRIPT: &[Step] = &[
    Step::key(Press::Space, "Space adds a line, and the log follows it"),
    Step::key(Press::Tab, "Tab to Load older"),
    Step::key(Press::Tab, "Tab to Drop oldest"),
    Step::key(Press::Tab, "Tab to Let go"),
    Step::key(Press::Tab, "Tab to the log"),
    Step::key(Press::PageUp, "Page Up scrolls up and lets go"),
    Step::key(Press::Tab, "Tab to Jump to latest"),
    Step::key(
        Press::Enter,
        "Enter glides to the end, and focus goes back to the log",
    )
    .hold(1.2),
];

pub static DEF: Def<StickStory> = Def {
    path: "Lists/Stick to bottom",
    init: || build_log(24.0),
    view,
    poll: None,
    size: (520.0, 480.0),
    widget: "build-log",
    variants: &[
        Variant {
            name: "Build log",
            apply: |_| {},
            start: "add",
            script: SCRIPT,
            pattern: Some(pattern),
        },
        Variant {
            name: "Wide threshold",
            apply: |s| *s = build_log(48.0),
            start: "add",
            script: SCRIPT,
            pattern: Some(pattern),
        },
    ],
};
