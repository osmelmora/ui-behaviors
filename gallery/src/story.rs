//! A story as data: its init, view, poll, variants and scripts, all plain fns and statics. The
//! Playground story, the pattern check and the reader replay are built from the same `Def`, on
//! the UI thread and on the reader's thread, so what the column reports is what the stage runs.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Duration;

use behaviors_rune::testing::{Pattern, check_pattern};
use rune::{Cx, El, Env, Play, Playground, Runtime, Story, Tx};

use crate::Root;
use crate::reader::{self, Report, Verdict};
use crate::script::{self, Step};

/// What every story state carries for the gallery: which variant made it, and whether its
/// column has drawn the variant's report yet.
#[derive(Clone, Copy, Debug, Default)]
pub struct Slot {
    pub variant: usize,
    shown: bool,
}

/// A story state with a [`Slot`].
pub trait Staged {
    fn slot(&self) -> &Slot;
    fn slot_mut(&mut self) -> &mut Slot;
}

/// One variant: its setup on a fresh state, the element its script starts from, the script,
/// and the pattern the checker runs, built from the state the variant made.
pub struct Variant<P: 'static> {
    pub name: &'static str,
    pub apply: fn(&mut P),
    /// Focused, with a visible ring, before the first key.
    pub start: &'static str,
    pub script: &'static [Step],
    pub check: Check<P>,
}

/// What the column's pattern verdict comes from.
pub enum Check<P: 'static> {
    /// The pattern the checker runs, built from the state the variant made.
    Pattern(fn(&P) -> Pattern),
    /// No check, for this reason, shown in the column: the transcript alone.
    Skipped(&'static str),
}

pub struct Def<P: 'static> {
    /// `"Group/Name"`.
    pub path: &'static str,
    pub init: fn() -> P,
    pub view: fn(&P, &mut Cx<P>) -> El,
    /// The story's own poll, such as `Window::poll`.
    pub poll: Option<fn(&mut P, f64, &mut Tx) -> bool>,
    /// The headless window the checker and the replay run in, in points.
    pub size: (f32, f32),
    /// The key of the widget's own element, which the stage keeps showing.
    pub widget: &'static str,
    pub variants: &'static [Variant<P>],
}

/// A [`Def`] with its state type erased, for the playground and the reader's thread.
pub trait Entry: Send + Sync {
    fn path(&self) -> &'static str;
    fn widget(&self) -> &'static str;
    fn variant_names(&self) -> Vec<&'static str>;
    fn script(&self, variant: usize) -> &'static [Step];
    /// Runs the pattern check and the replay, each on a fresh headless runtime.
    fn report(&self, variant: usize) -> Report;
    fn add_to(&'static self, playground: Playground<Root>) -> Playground<Root>;
}

impl<P: Staged + 'static> Def<P> {
    /// A fresh state on `variant`, as the stage makes it.
    pub fn state(&self, variant: usize) -> P {
        let mut p = (self.init)();
        if let Some(v) = self.variants.get(variant) {
            (v.apply)(&mut p);
        }
        p.slot_mut().variant = variant;
        p
    }

    /// A headless runtime on `variant`, with the story's poll, after its first frame.
    pub fn runtime(&self, variant: usize) -> Runtime<P> {
        let mut rt = Runtime::new(self.state(variant), self.view, self.size, Env::default());
        rt.poll = self.poll;
        rt.frame(0.0);
        rt
    }

    fn verdict(&self, variant: usize) -> Verdict {
        let v = &self.variants[variant];
        let pattern = match v.check {
            Check::Pattern(pattern) => pattern,
            Check::Skipped(why) => return Verdict::Skipped(why),
        };
        let checked = catch_unwind(AssertUnwindSafe(|| {
            let mut rt = self.runtime(variant);
            let pattern = pattern(&rt.state);
            check_pattern(&mut rt, pattern)
        }));
        match checked {
            Ok(result) => Verdict::Checked(result),
            Err(panic) => Verdict::Stopped(reader::panic_words(&panic)),
        }
    }
}

impl<P: Staged + 'static> Entry for Def<P> {
    fn path(&self) -> &'static str {
        self.path
    }

    fn widget(&self) -> &'static str {
        self.widget
    }

    fn variant_names(&self) -> Vec<&'static str> {
        self.variants.iter().map(|v| v.name).collect()
    }

    fn script(&self, variant: usize) -> &'static [Step] {
        self.variants[variant].script
    }

    fn report(&self, variant: usize) -> Report {
        let v = &self.variants[variant];
        let verdict = self.verdict(variant);
        let replay = catch_unwind(AssertUnwindSafe(|| {
            let mut rt = self.runtime(variant);
            reader::replay(&mut rt, v.start, v.script)
        }));
        let (lines, stopped) = match replay {
            Ok(lines) => (lines, None),
            Err(panic) => (Vec::new(), Some(reader::panic_words(&panic))),
        };
        Report {
            verdict,
            lines,
            replay_stopped: stopped,
        }
    }

    fn add_to(&'static self, playground: Playground<Root>) -> Playground<Root> {
        let path = self.path;
        let own_poll = self.poll;
        let mut story = Story::new(path, self.init, self.view)
            .poll(move |p: &mut P, t: f64, tx: &mut Tx| {
                let changed = own_poll.is_some_and(|poll| poll(p, t, tx));
                let ready = reader::report(path, p.slot().variant).is_some();
                let repaint = ready != p.slot().shown;
                p.slot_mut().shown = ready;
                if !ready {
                    tx.wake_after(Duration::from_millis(100));
                }
                changed || !ready || repaint
            })
            .trigger(
                'r',
                "Replay the script",
                move |p: &mut P, play: &mut Play<'_, P>| {
                    let v = &self.variants[p.slot().variant];
                    play.focus(v.start, true);
                    // The steps, and what they start, run on the story's timers, so keep them going.
                    crate::ticker::keep_awake(script::end(v.script) + crate::ticker::AFTER_INPUT);
                    // A recording whose script sends keys drives the story with them, so its
                    // keycaps are keys that reached the stage. R then only sets the start.
                    if script::recording_sends_keys() {
                        return;
                    }
                    for (step, at) in v.script.iter().zip(script::times(v.script)) {
                        let key = step.event();
                        play.after(at, move |_, play| play.press(key));
                    }
                },
            )
            .side(move |p: &P, cx: &mut Cx<P>| reader::column(path, p.slot().variant, cx));
        for (i, v) in self.variants.iter().enumerate() {
            story = story.variant(v.name, move |p: &mut P| {
                (v.apply)(p);
                p.slot_mut().variant = i;
            });
        }
        playground.story(story)
    }
}

/// `impl Staged for X` over a field named `slot`.
#[macro_export]
macro_rules! staged {
    ($t:ty) => {
        impl $crate::story::Staged for $t {
            fn slot(&self) -> &$crate::story::Slot {
                &self.slot
            }
            fn slot_mut(&mut self) -> &mut $crate::story::Slot {
                &mut self.slot
            }
        }
    };
}
