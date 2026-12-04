//! Toasts: short messages, such as "Saved" or "Couldn't upload photo.", that stack in a corner
//! of the window, are read to a screen reader, may carry an action, and close on their own after
//! a time that pauses while the user reads or uses them.
//!
//! A [`Toaster`] holds the queue, newest first. The newest [`Config::max_visible`] toasts show,
//! and the older ones wait with their timers stopped until a newer one closes. A shown toast
//! counts down its [`Lifetime`] while nothing pauses the toaster: the pointer over the toasts
//! ([`Pause::Hover`]), focus in them ([`Pause::Focus`]), the window inactive
//! ([`Pause::WindowBlur`]) or the window hidden ([`Pause::Hidden`]). Each reason is cleared on
//! its own, and a paused toast keeps the time it has left.
//!
//! Time counts in whole milliseconds, as vercel's timers do, and what comes due in the same
//! millisecond happens in the order its timer was set, as vercel's timers fire. Toasts whose time
//! runs out together close in the order their countdowns started, countdowns that start together
//! start newest first, and a batch is read after a close in its millisecond whose countdown
//! started before the batch last began to wait, and before one that started later. So a toast
//! that shows alone and lives 0.1 s closes as its batch comes due, unread. A tick anywhere in
//! that millisecond handles them, and [`Toaster::next_wake`] gives the exact time the first comes
//! due.
//!
//! Each version of a shown toast is read once: its title and its description, with a sentence
//! stop between them unless the title already ends one. Toasts that show close together are
//! read together, newest first: as in vercel, a waiting reading waits again for 0.1 s after each
//! add, update or close, but no longer than 0.4 s from its first toast. An
//! [`Priority::Assertive`] toast interrupts the reader, and a [`Priority::Polite`] one waits for
//! a pause. Errors are assertive unless their options say otherwise. A toast that a newer one
//! pushes out of view before its batch is read was marked read as it showed, so when it shows
//! again after the batch was read, it is not read unless it was updated meanwhile, as in vercel.
//!
//! Time is an input. [`Toaster::next_wake`] says when the host must call [`Toaster::tick`], and
//! a tick at that time closes the toasts whose time ran out and returns what to read. Every other
//! call that takes `now` catches up first, as ticks on time would have: it closes each toast whose
//! time ran out before `now`'s millisecond and reads each batch that came due before it, each at
//! its own time, and only then makes its own change. The next tick returns what that catch-up
//! closed and read, ahead of anything newer, and [`Toaster::next_wake`] is no later than that
//! call's `now` until it does. So a late call closes the same toasts, in the same order, and
//! reads the same words as ticks on time followed by the call. A host whose app must hear each
//! close before the call that follows it calls [`Toaster::catch_up`] first, which returns that
//! work at once, as the Rune adapter does. A close or a reading due in `now`'s own millisecond
//! waits for the tick, so the call acts first, as in vercel: a JavaScript timer that comes due
//! while vercel's code runs waits for that code to end.
//!
//! A promise toast is two calls. [`Toaster::add`] with [`Kind::Loading`] shows a toast that
//! stays until it is updated. When the work ends, [`Toaster::update`] with [`Kind::Success`] or
//! [`Kind::Error`] turns it into the result, with a fresh default lifetime, or
//! [`Toaster::dismiss`] closes it. `update` returns `false` for a toast the user dismissed while
//! it was loading, so it stays closed.
//!
//! Ported from vercel's toast (`packages/core/src/components/toast/toaster.ts`,
//! `toast-timers.ts` and `toast-api.ts`). These choices differ:
//!
//! - Vercel's timers fire on their own. Here the host calls [`Toaster::tick`], which handles
//!   every expiry and every reading that came due, in the order vercel's timers would fire, and
//!   every other call handles them before its own change.
//! - Vercel makes an id when the options have none. Here the app gives every toast a key.
//! - Vercel's `onDismiss` can refuse a close, and a refused timeout counts its whole duration
//!   again. Here a close always happens, and the host learns of it.
//! - Vercel's action can return a Promise that keeps the toast open and the button pending until
//!   it settles. Here an action is done when it is pressed.
//! - Vercel's options carry an action's link, and data of the app's own for rendering. Here the
//!   app keeps such data by key.
//! - Vercel's `update` clears a field set to `undefined`. Here a field left `None` keeps its
//!   value, so an update can't remove a description, an action or a cancel button.
//! - Vercel reads the text its title and description parts render. Here the words are the
//!   [`Options::title`] and [`Options::description`] strings, trimmed.
//! - Vercel pauses for any reason a string names, and while its region is off the page. Here
//!   [`Pause`] has the four reasons the region itself reports.
//! - Vercel returns two readings when a batch holds both priorities, one per live region. So
//!   does [`Tick::announce`], assertive first. A host with one announcer joins them.
//! - Vercel's swipe to dismiss, its stack heights and offsets, and its enter and exit animations
//!   are left out. [`Toaster::shown`] gives each shown toast's place in the stack.
//! - [`Config::max_visible`] is fixed when the toaster is made. Vercel's can change.
//! - Vercel's close part closes a toast whatever its `dismissible` says, as its code does, though
//!   its docs say otherwise. Here [`Reason::Close`] does the same, and [`Reason::Escape`] is
//!   refused for a toast that is not dismissible.
//!
//! Every call costs O(n) in the toasts queued, plus the words it copies. A call that closes k
//! toasts as it catches up, a [`Toaster::tick`] or any other, costs O(n + k log n), plus the words
//! it reads.
//!
//! # Example
//!
//! ```
//! use ui_behaviors::toast::{Config, Options, Priority, Toaster};
//!
//! let mut toaster: Toaster<u32> = Toaster::new(Config::default());
//! toaster.add(1, Options::new("Saved").description("Just now"), 0.0);
//!
//! // The reading waits 0.1 s for more toasts to arrive.
//! assert_eq!(toaster.next_wake(), Some(0.1));
//! let tick = toaster.tick(0.1);
//! assert_eq!(tick.announce[0].words, "Saved. Just now");
//! assert_eq!(tick.announce[0].priority, Priority::Polite);
//!
//! // Five seconds from when it showed, it closes.
//! assert_eq!(toaster.next_wake(), Some(5.0));
//! assert_eq!(toaster.tick(5.0).closed, [1]);
//! assert!(toaster.toasts().is_empty());
//! ```

use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::time::Duration;

/// What a toast is about. The host styles it by kind, and an error is read assertively.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    /// A plain message.
    #[default]
    Default,
    /// Something worked.
    Success,
    /// Something failed. Read assertively unless its options give a priority.
    Error,
    /// News.
    Info,
    /// Something needs care.
    Warning,
    /// Work runs. Stays until updated or dismissed unless its options give a lifetime.
    Loading,
}

/// How a screen reader reads a toast.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Priority {
    /// Waits for the reader to finish what it is saying.
    Polite,
    /// Interrupts the reader.
    Assertive,
}

/// How long a toast shows while nothing pauses it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lifetime {
    /// It closes after this long. A lifetime longer than `u32::MAX` seconds, about 136 years,
    /// counts that long, so the wake [`Toaster::next_wake`] gives minus `now` always fits a
    /// `Duration` a host can sleep for.
    For(Duration),
    /// It stays until it is dismissed, as vercel's `Infinity` does.
    UntilDismissed,
}

const LONGEST_LIFETIME: Duration = Duration::from_secs(u32::MAX as u64);

/// Why a toast closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// Its time ran out.
    Timeout,
    /// Its close button was pressed.
    Close,
    /// Escape was pressed while it had focus. Refused for a toast that is not dismissible.
    Escape,
    /// Its action was pressed, and the action dismisses.
    Action,
    /// The app closed it.
    Programmatic,
}

/// Why the shown toasts' timers stop. Each reason holds until it is cleared, whatever the
/// others do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pause {
    /// The pointer is over the toasts.
    Hover,
    /// Focus is in the toasts.
    Focus,
    /// The window is not the active one.
    WindowBlur,
    /// The window is hidden or minimized.
    Hidden,
}

impl Pause {
    const fn bit(self) -> u8 {
        match self {
            Pause::Hover => 1,
            Pause::Focus => 2,
            Pause::WindowBlur => 4,
            Pause::Hidden => 8,
        }
    }
}

/// A button in the toast that does something, such as Undo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Action {
    /// The button's words.
    pub label: String,
    /// Whether pressing it closes the toast. Vercel's default is `true`.
    pub dismisses: bool,
}

impl Action {
    /// An action labelled `label` that closes the toast when pressed.
    pub fn new(label: impl Into<String>) -> Self {
        Action {
            label: label.into(),
            dismisses: true,
        }
    }
}

/// What a toast says and does. [`Toaster::add`] fills in what a new toast leaves out, and
/// [`Toaster::update`] keeps what an update leaves out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// The main message.
    pub title: Option<String>,
    /// More detail, read after the title.
    pub description: Option<String>,
    /// What it is about. Default: [`Kind::Default`].
    pub kind: Option<Kind>,
    /// How long it shows. Default: [`Config::duration`], and [`Lifetime::UntilDismissed`] for
    /// [`Kind::Loading`]. A change of kind drops the old lifetime for the new kind's default.
    pub lifetime: Option<Lifetime>,
    /// How it is read. Default: assertive for [`Kind::Error`], polite otherwise. A change of
    /// kind drops the old priority for the new kind's default.
    pub priority: Option<Priority>,
    /// A button that does something, such as Undo.
    pub action: Option<Action>,
    /// The words of a button that closes it, such as Dismiss.
    pub cancel: Option<String>,
    /// Whether Escape closes it. Default: `true`. Its timer, its close button and the app close
    /// it either way.
    pub dismissible: Option<bool>,
}

impl Options {
    /// Options with a title and nothing else.
    pub fn new(title: impl Into<String>) -> Self {
        Options {
            title: Some(title.into()),
            ..Options::default()
        }
    }

    /// These options with a description.
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// These options with a kind.
    pub fn kind(mut self, kind: Kind) -> Self {
        self.kind = Some(kind);
        self
    }

    /// These options with a lifetime.
    pub fn lifetime(mut self, lifetime: Lifetime) -> Self {
        self.lifetime = Some(lifetime);
        self
    }

    /// These options with an action.
    pub fn action(mut self, action: Action) -> Self {
        self.action = Some(action);
        self
    }

    /// These options with a cancel button labelled `label`.
    pub fn cancel(mut self, label: impl Into<String>) -> Self {
        self.cancel = Some(label.into());
        self
    }
}

/// A toaster's settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    /// How long a toast shows when its options give no lifetime, counted as
    /// [`Lifetime::For`] counts it. Default: 5 s, as in vercel.
    pub duration: Duration,
    /// How many toasts show at once. Older ones wait with their timers stopped. Default: 3, as
    /// in vercel.
    pub max_visible: usize,
    /// Whether the stack is always expanded. Otherwise it expands while the pointer or focus is
    /// in it. Default: `false`.
    pub expanded: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            duration: Duration::from_secs(5),
            max_visible: 3,
            expanded: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Countdown {
    Never,
    Stopped { left: f64 },
    Running { due: f64, timer: u64 },
}

impl Countdown {
    fn unstarted(lifetime: Lifetime) -> Countdown {
        match lifetime {
            Lifetime::For(duration) => Countdown::Stopped {
                left: duration.min(LONGEST_LIFETIME).as_secs_f64(),
            },
            Lifetime::UntilDismissed => Countdown::Never,
        }
    }

    fn start(self, now: f64, timers_set: &mut u64) -> Countdown {
        match self {
            Countdown::Stopped { left } => {
                *timers_set += 1;
                Countdown::Running {
                    due: now + left,
                    timer: *timers_set,
                }
            }
            countdown => countdown,
        }
    }

    fn stop(self, now: f64) -> Countdown {
        match self {
            Countdown::Running { due, .. } => Countdown::Stopped {
                left: (due - now).max(0.0),
            },
            countdown => countdown,
        }
    }

    fn due(self) -> Option<f64> {
        match self {
            Countdown::Running { due, .. } => Some(due),
            Countdown::Never | Countdown::Stopped { .. } => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Joined {
    version: u64,
    batch: u64,
}

/// One toast in the queue.
#[derive(Clone, Debug)]
pub struct Toast<K> {
    key: K,
    title: String,
    description: Option<String>,
    kind: Kind,
    lifetime: Lifetime,
    priority: Priority,
    action: Option<Action>,
    cancel: Option<String>,
    dismissible: bool,
    version: u64,
    countdown: Countdown,
    joined: Option<Joined>,
}

impl<K> Toast<K> {
    /// The app's key for it.
    pub fn key(&self) -> &K {
        &self.key
    }

    /// The main message. Empty when its options gave none.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// More detail, read after the title.
    pub fn description(&self) -> Option<&str> {
        self.description.as_deref()
    }

    /// What it is about.
    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// How long it shows while nothing pauses it.
    pub fn lifetime(&self) -> Lifetime {
        self.lifetime
    }

    /// How it is read.
    pub fn priority(&self) -> Priority {
        self.priority
    }

    /// Its action button, if it has one.
    pub fn action(&self) -> Option<&Action> {
        self.action.as_ref()
    }

    /// The words of its cancel button, if it has one.
    pub fn cancel(&self) -> Option<&str> {
        self.cancel.as_deref()
    }

    /// Whether Escape closes it.
    pub fn dismissible(&self) -> bool {
        self.dismissible
    }

    fn new(key: K, options: Options, duration: Duration) -> Self {
        let kind = options.kind.unwrap_or_default();
        let lifetime = options.lifetime.unwrap_or(default_lifetime(kind, duration));
        Toast {
            key,
            title: options.title.unwrap_or_default(),
            description: options.description,
            kind,
            lifetime,
            priority: options.priority.unwrap_or(default_priority(kind)),
            action: options.action,
            cancel: options.cancel,
            dismissible: options.dismissible.unwrap_or(true),
            version: 0,
            countdown: Countdown::unstarted(lifetime),
            joined: None,
        }
    }

    fn update(&mut self, options: Options, duration: Duration) {
        let kind = options.kind.unwrap_or(self.kind);
        let same_kind = kind == self.kind;
        self.lifetime = match options.lifetime {
            Some(lifetime) => lifetime,
            None if same_kind => self.lifetime,
            None => default_lifetime(kind, duration),
        };
        self.priority = match options.priority {
            Some(priority) => priority,
            None if same_kind => self.priority,
            None => default_priority(kind),
        };
        self.kind = kind;
        if let Some(title) = options.title {
            self.title = title;
        }
        self.description = options.description.or(self.description.take());
        self.action = options.action.or(self.action.take());
        self.cancel = options.cancel.or(self.cancel.take());
        self.dismissible = options.dismissible.unwrap_or(self.dismissible);
        self.version += 1;
        self.countdown = Countdown::unstarted(self.lifetime);
    }

    fn join(&mut self, batch: u64) -> bool {
        let unread = self
            .joined
            .is_none_or(|joined| joined.version != self.version);
        if unread {
            self.joined = Some(Joined {
                version: self.version,
                batch,
            });
        }
        unread
    }

    fn waits_in(&self, batch: Option<Batch>) -> bool {
        let (Some(batch), Some(joined)) = (batch, self.joined) else {
            return false;
        };
        joined.batch == batch.number
    }

    fn words(&self) -> String {
        let parts = [Some(self.title.as_str()), self.description.as_deref()];
        sentences(parts.into_iter().flatten().map(str::trim))
    }
}

fn default_lifetime(kind: Kind, duration: Duration) -> Lifetime {
    match kind {
        Kind::Loading => Lifetime::UntilDismissed,
        _ => Lifetime::For(duration),
    }
}

fn default_priority(kind: Kind) -> Priority {
    match kind {
        Kind::Error => Priority::Assertive,
        _ => Priority::Polite,
    }
}

/// One reading for the host's announcer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Announcement {
    /// How to read it.
    pub priority: Priority,
    /// What to read: the toasts of one batch with this priority, newest first.
    pub words: String,
}

/// What one [`Toaster::tick`] did.
#[must_use = "read `announce` and tell the app about `closed`"]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tick<K> {
    /// The toasts whose time ran out, in the order they closed. They are gone from the queue.
    pub closed: Vec<K>,
    /// What to read now: at most one reading per priority for each batch that came due,
    /// assertive first.
    pub announce: Vec<Announcement>,
}

impl<K> Tick<K> {
    /// [`Tick::announce`] as one reading, for a host with one announcer: assertive when any
    /// reading is, its words in the order of [`Tick::announce`] with the same sentence stops.
    /// `None` when there is nothing to read. O(the words).
    pub fn reading(&self) -> Option<Announcement> {
        let first = self.announce.first()?;
        let assertive = self
            .announce
            .iter()
            .any(|a| a.priority == Priority::Assertive);
        Some(Announcement {
            priority: match assertive {
                true => Priority::Assertive,
                false => first.priority,
            },
            words: sentences(self.announce.iter().map(|a| a.words.as_str())),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Batch {
    number: u64,
    since: f64,
    due: f64,
    timer: u64,
}

const GATHER: f64 = 0.1;
const GATHER_AT_MOST: f64 = 0.4;

#[derive(Clone, Copy, Debug)]
struct Expiry {
    due: f64,
    timer: u64,
    at: usize,
}

impl Expiry {
    fn fires_before(&self, batch: Batch) -> bool {
        let millisecond = millis(self.due).total_cmp(&millis(batch.due));
        millisecond.then(self.timer.cmp(&batch.timer)).is_lt()
    }
}

impl Ord for Expiry {
    /// [`BinaryHeap`] pops its greatest, so the countdown that ends in the first millisecond,
    /// then the one whose timer was set first, is the greatest.
    fn cmp(&self, other: &Self) -> Ordering {
        let millisecond = millis(other.due).total_cmp(&millis(self.due));
        millisecond.then(other.timer.cmp(&self.timer))
    }
}

impl PartialOrd for Expiry {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Expiry {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Expiry {}

/// A catch-up in progress. The toasts it closes stay in the queue, each marked with its place in
/// `closing`, until the catch-up ends, so a close shifts no other toast.
struct CatchUp {
    expiries: BinaryHeap<Expiry>,
    to_read: Vec<usize>,
    closing: Vec<Option<usize>>,
    closed: usize,
    next_shown: usize,
    announce: Vec<Announcement>,
}

impl CatchUp {
    fn gone(&self, at: usize) -> bool {
        self.closing.get(at).is_some_and(Option::is_some)
    }
}

/// A queue of toasts and their timers. See the module docs.
#[derive(Clone, Debug)]
pub struct Toaster<K> {
    config: Config,
    toasts: Vec<Toast<K>>,
    pauses: u8,
    batch: Option<Batch>,
    batches_started: u64,
    timers_set: u64,
    latest_change: f64,
    caught_up: Tick<K>,
    caught_up_since: Option<f64>,
}

impl<K: PartialEq> Toaster<K> {
    /// No toasts, nothing paused.
    pub fn new(config: Config) -> Self {
        Toaster {
            config,
            toasts: Vec::new(),
            pauses: 0,
            batch: None,
            batches_started: 0,
            timers_set: 0,
            latest_change: f64::NEG_INFINITY,
            caught_up: nothing(),
            caught_up_since: None,
        }
    }

    /// The settings it was made with.
    pub fn config(&self) -> Config {
        self.config
    }

    /// Every toast, newest first, those waiting for room included. O(1).
    pub fn toasts(&self) -> &[Toast<K>] {
        &self.toasts
    }

    /// The toasts that show, newest first: the first [`Config::max_visible`] of
    /// [`Toaster::toasts`]. A toast's index here is its place in the stack, 0 in front. O(1).
    pub fn shown(&self) -> &[Toast<K>] {
        &self.toasts[..self.toasts.len().min(self.config.max_visible)]
    }

    /// The toast keyed `key`. O(n).
    pub fn get(&self, key: &K) -> Option<&Toast<K>> {
        self.toasts.iter().find(|toast| toast.key == *key)
    }

    /// Whether the stack lays its toasts out one above the other: always with
    /// [`Config::expanded`], otherwise while the pointer or focus is in it. O(1).
    pub fn expanded(&self) -> bool {
        self.config.expanded || self.paused_by(Pause::Hover) || self.paused_by(Pause::Focus)
    }

    /// Whether `reason` holds the timers now. O(1).
    pub fn paused_by(&self, reason: Pause) -> bool {
        self.pauses & reason.bit() != 0
    }

    /// Shows a toast keyed `key`, in front, with `options` and the defaults for what they leave
    /// out. A toast keyed `key` that is still queued is updated in its place instead, as
    /// [`Toaster::update`] does. Catches up first, as the module docs say. O(n).
    pub fn add(&mut self, key: K, options: Options, now: f64) {
        self.run_until(millis(now) - 1.0);
        if let Some(at) = self.position(&key) {
            self.change(at, options, now);
            return;
        }
        let toast = Toast::new(key, options, self.config.duration);
        self.toasts.insert(0, toast);
        self.retime(now);
        self.gather(now);
    }

    /// Changes the queued toast keyed `key`: what `options` set replaces what it had, its
    /// countdown starts over, and it is read again. Returns `false` when no toast is keyed
    /// `key`, so a late update never brings back a closed toast. Catches up first, so `false`
    /// also for a toast whose time ran out before `now`. O(n).
    pub fn update(&mut self, key: &K, options: Options, now: f64) -> bool {
        self.run_until(millis(now) - 1.0);
        match self.position(key) {
            Some(at) => {
                self.change(at, options, now);
                true
            }
            None => false,
        }
    }

    /// Closes the toast keyed `key` for `reason`. Returns whether it closed: `false` when no
    /// toast is keyed `key`, or for [`Reason::Escape`] on a toast that is not dismissible. A
    /// toast waiting for room shows in its place. Catches up first, so `false` also for a toast
    /// whose time ran out before `now`, which the next tick reports. O(n).
    pub fn dismiss(&mut self, key: &K, reason: Reason, now: f64) -> bool {
        self.run_until(millis(now) - 1.0);
        let Some(at) = self.position(key) else {
            return false;
        };
        if reason == Reason::Escape && !self.toasts[at].dismissible {
            return false;
        }
        self.toasts.remove(at);
        self.retime(now);
        self.gather(now);
        true
    }

    /// Closes every toast, as the app does. Returns their keys, newest first. Catches up first,
    /// so a toast whose time ran out before `now` is not among them: the next tick reports it.
    /// O(n).
    pub fn dismiss_all(&mut self, now: f64) -> Vec<K> {
        self.run_until(millis(now) - 1.0);
        let closed = self.toasts.drain(..).map(|toast| toast.key).collect();
        self.gather(now);
        closed
    }

    /// Stops the shown toasts' timers for `reason` until [`Toaster::resume`] clears it. Each
    /// keeps the time it has left, none when its time ran out in `now`'s millisecond, so it
    /// closes on the first tick after it resumes. Catches up first. O(n).
    pub fn pause(&mut self, reason: Pause, now: f64) {
        self.run_until(millis(now) - 1.0);
        self.pauses |= reason.bit();
        self.retime(now);
    }

    /// Clears `reason`. The timers run again once no reason holds them. Catches up first. O(n).
    pub fn resume(&mut self, reason: Pause, now: f64) {
        self.run_until(millis(now) - 1.0);
        self.pauses &= !reason.bit();
        self.retime(now);
    }

    /// When the host must call [`Toaster::tick`]: the first time a shown toast's countdown ends
    /// or the waiting batch is read, or, while a call's catch-up waits for a tick or
    /// [`Toaster::catch_up`] to return it, the time it began. `None` while none of these waits.
    /// O(n).
    pub fn next_wake(&self) -> Option<f64> {
        (self.caught_up_since.into_iter())
            .chain(self.next_due())
            .min_by(f64::total_cmp)
    }

    /// The clock reached `now`: closes each toast whose countdown ended and reads each batch
    /// that came due, in the order they came due, and returns them after what the calls since
    /// the last tick caught up on that [`Toaster::catch_up`] did not return. What came due in
    /// the same millisecond goes in the order its timer was set, as the module docs say. A late
    /// tick handles each close at its own time, and a toast that shows because another closed
    /// starts its countdown at that close's time. A batch still waits from the latest add,
    /// update or dismissal, so a toast added just before a late tick waits its 0.1 s.
    /// O(n + k log n) when k toasts close.
    pub fn tick(&mut self, now: f64) -> Tick<K> {
        self.run_until(millis(now));
        self.take_caught_up()
    }

    /// Closes each toast whose time ran out before `now`'s millisecond and reads each batch that
    /// came due before it, as every other call that takes `now` does first, and returns them
    /// after what earlier calls caught up on that no tick returned. What is due in `now`'s own
    /// millisecond waits for the tick. A host that tells its app of each close calls this before
    /// each other call, so the app hears what came due ahead of that call's own change, and never
    /// takes a new toast that reuses a closed one's key for the toast that closed.
    /// O(n + k log n) when k toasts close.
    pub fn catch_up(&mut self, now: f64) -> Tick<K> {
        self.run_until(millis(now) - 1.0);
        self.take_caught_up()
    }

    /// The seconds the toast keyed `key` has left at `now`, paused or running. `None` for a
    /// toast that stays until dismissed, or when no toast is keyed `key`. O(n).
    pub fn remaining(&self, key: &K, now: f64) -> Option<f64> {
        match self.get(key)?.countdown {
            Countdown::Never => None,
            Countdown::Stopped { left } => Some(left),
            Countdown::Running { due, .. } => Some((due - now).max(0.0)),
        }
    }

    /// Where focus goes when the shown toast keyed `key` closes while it has focus: the next
    /// shown toast, else the one before it. `None` when it is the only one shown, or isn't
    /// shown: focus then goes back where it was before it came into the toasts. O(n).
    pub fn focus_after_close(&self, key: &K) -> Option<&K> {
        let shown = self.shown();
        let at = shown.iter().position(|toast| toast.key == *key)?;
        let next = shown
            .get(at + 1)
            .or_else(|| at.checked_sub(1).map(|i| &shown[i]));
        next.map(|toast| &toast.key)
    }

    fn position(&self, key: &K) -> Option<usize> {
        self.toasts.iter().position(|toast| toast.key == *key)
    }

    fn next_due(&self) -> Option<f64> {
        let expiries = self
            .shown()
            .iter()
            .filter_map(|toast| toast.countdown.due());
        expiries
            .chain(self.batch.map(|batch| batch.due))
            .min_by(f64::total_cmp)
    }

    /// Closes each toast whose countdown ended by millisecond `last` and reads each batch that
    /// came due by then, in the order vercel's timers would fire, and keeps them for the next
    /// [`Toaster::tick`] or [`Toaster::catch_up`].
    fn run_until(&mut self, last: f64) {
        let Some(first) = self.next_due().filter(|&due| millis(due) <= last) else {
            return;
        };
        let shown = self.shown().len();
        let expiries =
            self.toasts[..shown]
                .iter()
                .enumerate()
                .filter_map(|(at, toast)| match toast.countdown {
                    Countdown::Running { due, timer } => Some(Expiry { due, timer, at }),
                    Countdown::Never | Countdown::Stopped { .. } => None,
                });
        let mut run = CatchUp {
            expiries: expiries.collect(),
            to_read: (0..shown)
                .filter(|&at| self.toasts[at].waits_in(self.batch))
                .collect(),
            closing: Vec::new(),
            closed: 0,
            next_shown: shown,
            announce: Vec::new(),
        };
        loop {
            let reading = self.batch.filter(|batch| millis(batch.due) <= last);
            let expiry = run.expiries.peek().copied();
            let expiry = expiry.filter(|expiry| millis(expiry.due) <= last);
            match (reading, expiry) {
                (Some(batch), Some(expiry)) if expiry.fires_before(batch) => self.expire(&mut run),
                (Some(_), _) => self.read(&mut run),
                (None, Some(_)) => self.expire(&mut run),
                (None, None) => break,
            }
        }
        let closed = self.take_closed(&run);
        if !(closed.is_empty() && run.announce.is_empty()) {
            self.caught_up_since.get_or_insert(first);
        }
        self.caught_up.closed.extend(closed);
        self.caught_up.announce.extend(run.announce);
    }

    fn take_caught_up(&mut self) -> Tick<K> {
        self.caught_up_since = None;
        std::mem::replace(&mut self.caught_up, nothing())
    }

    fn change(&mut self, at: usize, options: Options, now: f64) {
        self.toasts[at].update(options, self.config.duration);
        self.retime(now);
        self.gather(now);
    }

    fn retime(&mut self, now: f64) {
        let run = self.pauses == 0;
        let shown = self.config.max_visible;
        for (at, toast) in self.toasts.iter_mut().enumerate() {
            toast.countdown = match at < shown && run {
                true => toast.countdown.start(now, &mut self.timers_set),
                false => toast.countdown.stop(now),
            };
        }
    }

    fn gather(&mut self, now: f64) {
        let batch = self.batch_to_join();
        let mut joined = false;
        for toast in self.toasts.iter_mut().take(self.config.max_visible) {
            joined |= toast.join(batch);
        }
        self.wait_again(joined, now);
    }

    fn batch_to_join(&self) -> u64 {
        self.batch
            .map_or(self.batches_started + 1, |batch| batch.number)
    }

    /// Vercel's `scheduleAnnouncement`, which its region runs on every change to the queue,
    /// after it starts the countdowns the change starts. Each run sets the batch's timer again. A
    /// change whose `now` is behind the latest change's waits from the latest, so no toast is
    /// read sooner than it would have been.
    fn wait_again(&mut self, joined: bool, now: f64) {
        self.latest_change = self.latest_change.max(now);
        let now = self.latest_change;
        let (number, since) = match (self.batch, joined) {
            (Some(batch), _) => (batch.number, batch.since),
            (None, true) => {
                self.batches_started += 1;
                (self.batches_started, now)
            }
            (None, false) => return,
        };
        let wait = (since + GATHER_AT_MOST - now).clamp(0.0, GATHER);
        self.timers_set += 1;
        self.batch = Some(Batch {
            number,
            since,
            due: now + wait,
            timer: self.timers_set,
        });
    }

    fn expire(&mut self, run: &mut CatchUp) {
        let Some(expiry) = run.expiries.pop() else {
            return;
        };
        if run.closing.is_empty() {
            run.closing = vec![None; self.toasts.len()];
        }
        run.closing[expiry.at] = Some(run.closed);
        run.closed += 1;
        let batch = self.batch_to_join();
        let joined = match self.toasts.get_mut(run.next_shown) {
            Some(toast) => {
                toast.countdown = toast.countdown.start(expiry.due, &mut self.timers_set);
                if let Countdown::Running { due, timer } = toast.countdown {
                    run.expiries.push(Expiry {
                        due,
                        timer,
                        at: run.next_shown,
                    });
                }
                toast.join(batch)
            }
            None => false,
        };
        self.wait_again(joined, expiry.due);
        if self
            .toasts
            .get(run.next_shown)
            .is_some_and(|toast| toast.waits_in(self.batch))
        {
            run.to_read.push(run.next_shown);
        }
        run.next_shown += 1;
    }

    fn read(&mut self, run: &mut CatchUp) {
        self.batch = None;
        let mut assertive = Vec::new();
        let mut polite = Vec::new();
        for at in std::mem::take(&mut run.to_read) {
            if run.gone(at) {
                continue;
            }
            let toast = &self.toasts[at];
            let words = toast.words();
            if words.is_empty() {
                continue;
            }
            match toast.priority {
                Priority::Assertive => assertive.push(words),
                Priority::Polite => polite.push(words),
            }
        }
        for (priority, texts) in [(Priority::Assertive, assertive), (Priority::Polite, polite)] {
            if !texts.is_empty() {
                run.announce.push(Announcement {
                    priority,
                    words: sentences(texts.iter().map(String::as_str)),
                });
            }
        }
    }

    fn take_closed(&mut self, run: &CatchUp) -> Vec<K> {
        if run.closed == 0 {
            return Vec::new();
        }
        let mut closed: Vec<Option<K>> = (0..run.closed).map(|_| None).collect();
        let queue = std::mem::take(&mut self.toasts);
        for (toast, place) in queue.into_iter().zip(&run.closing) {
            match place {
                Some(place) => closed[*place] = Some(toast.key),
                None => self.toasts.push(toast),
            }
        }
        closed.into_iter().flatten().collect()
    }
}

fn nothing<K>() -> Tick<K> {
    Tick {
        closed: Vec::new(),
        announce: Vec::new(),
    }
}

/// `at` in whole milliseconds, as vercel's timers count.
fn millis(at: f64) -> f64 {
    (at * 1000.0).round()
}

fn sentences<'a>(texts: impl IntoIterator<Item = &'a str>) -> String {
    let mut all = String::new();
    for text in texts.into_iter().filter(|text| !text.is_empty()) {
        if !all.is_empty() {
            let ends_a_sentence = all.ends_with(['.', '!', '?', '…', '。', '！', '？']);
            all.push_str(if ends_a_sentence { " " } else { ". " });
        }
        all.push_str(text);
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toaster() -> Toaster<&'static str> {
        Toaster::new(Config::default())
    }

    fn keys(toasts: &[Toast<&'static str>]) -> Vec<&'static str> {
        toasts.iter().map(|toast| toast.key).collect()
    }

    fn secs(seconds: u64) -> Lifetime {
        Lifetime::For(Duration::from_secs(seconds))
    }

    fn said(priority: Priority, words: &str) -> Announcement {
        Announcement {
            priority,
            words: words.into(),
        }
    }

    #[test]
    fn a_toast_shows_newest_first_with_the_defaults() {
        let mut t = toaster();
        t.add("a", Options::new("Saved"), 0.0);
        t.add("b", Options::new("Deleted").description("report.pdf"), 0.0);
        assert_eq!(keys(t.toasts()), ["b", "a"]);
        let saved = t.get(&"a").unwrap();
        assert_eq!(saved.title(), "Saved");
        assert_eq!(saved.kind(), Kind::Default);
        assert_eq!(saved.lifetime(), secs(5));
        assert_eq!(saved.priority(), Priority::Polite);
        assert!(saved.dismissible());
        assert_eq!(t.get(&"b").unwrap().description(), Some("report.pdf"));
    }

    #[test]
    fn errors_are_assertive_and_loading_stays() {
        let mut t = toaster();
        t.add("e", Options::new("Failed").kind(Kind::Error), 0.0);
        t.add("l", Options::new("Saving").kind(Kind::Loading), 0.0);
        t.add("s", Options::new("Saved").kind(Kind::Success), 0.0);
        let error = t.get(&"e").unwrap();
        assert_eq!(
            (error.priority(), error.lifetime()),
            (Priority::Assertive, secs(5))
        );
        let loading = t.get(&"l").unwrap();
        assert_eq!(loading.lifetime(), Lifetime::UntilDismissed);
        let success = t.get(&"s").unwrap();
        assert_eq!(
            (success.priority(), success.lifetime()),
            (Priority::Polite, secs(5))
        );
    }

    #[test]
    fn the_toasters_duration_is_the_default_and_until_dismissed_stays() {
        let config = Config {
            duration: Duration::from_secs(8),
            ..Config::default()
        };
        let mut t = Toaster::new(config);
        t.add("a", Options::new("A"), 0.0);
        let stays = Options::new("B").lifetime(Lifetime::UntilDismissed);
        t.add("b", stays, 0.0);
        let lifetimes: Vec<Lifetime> = t.toasts().iter().map(Toast::lifetime).collect();
        assert_eq!(lifetimes, [Lifetime::UntilDismissed, secs(8)]);
        let _ = t.tick(1000.0);
        assert_eq!(keys(t.toasts()), ["b"]);
    }

    #[test]
    fn a_key_still_queued_is_updated_in_its_place_not_added_again() {
        let mut t = toaster();
        t.add("upload", Options::new("Uploading"), 0.0);
        t.add("other", Options::new("Other"), 0.0);
        t.add("upload", Options::new("Uploaded"), 1.0);
        assert_eq!(keys(t.toasts()), ["other", "upload"]);
        assert_eq!(t.get(&"upload").unwrap().title(), "Uploaded");
    }

    #[test]
    fn an_update_keeps_what_it_leaves_out_and_never_brings_back_a_closed_toast() {
        let mut t = toaster();
        t.add("a", Options::new("Saving").description("report.pdf"), 0.0);
        let saved = Options::new("Saved").kind(Kind::Success);
        assert!(t.update(&"a", saved, 0.0));
        let toast = t.get(&"a").unwrap();
        assert_eq!(
            (toast.title(), toast.description(), toast.kind()),
            ("Saved", Some("report.pdf"), Kind::Success)
        );
        assert!(t.dismiss(&"a", Reason::Programmatic, 0.0));
        assert!(!t.update(&"a", Options::new("Again"), 0.0));
        assert!(t.toasts().is_empty());
    }

    #[test]
    fn dismiss_closes_one_toast_and_dismiss_all_closes_every_one() {
        let mut t = toaster();
        for key in ["a", "b", "c"] {
            t.add(key, Options::new(key), 0.0);
        }
        assert!(t.dismiss(&"a", Reason::Programmatic, 0.0));
        assert_eq!(keys(t.toasts()), ["c", "b"]);
        assert!(!t.dismiss(&"a", Reason::Programmatic, 0.0));
        assert_eq!(t.dismiss_all(0.0), ["c", "b"]);
        assert!(t.toasts().is_empty());
    }

    #[test]
    fn escape_is_refused_for_a_toast_that_is_not_dismissible_and_close_is_not() {
        let mut t = toaster();
        let kept = Options {
            dismissible: Some(false),
            ..Options::new("Unsaved")
        };
        t.add("a", kept, 0.0);
        assert!(!t.dismiss(&"a", Reason::Escape, 0.0));
        assert_eq!(keys(t.toasts()), ["a"]);
        assert!(t.dismiss(&"a", Reason::Close, 0.0));
    }

    #[test]
    fn a_promise_toast_loads_then_shows_its_result_with_a_fresh_lifetime() {
        let mut t = toaster();
        t.add("p", Options::new("Saving").kind(Kind::Loading), 0.0);
        let _ = t.tick(100.0);
        assert_eq!(keys(t.toasts()), ["p"], "loading stays");
        let saved = Options::new("Saved report.pdf").kind(Kind::Success);
        assert!(t.update(&"p", saved, 100.0));
        let toast = t.get(&"p").unwrap();
        assert_eq!(toast.lifetime(), secs(5));
        assert_eq!(t.remaining(&"p", 100.0), Some(5.0));
        let failed = Options::new("Failed")
            .description("offline")
            .kind(Kind::Error);
        assert!(t.update(&"p", failed, 101.0));
        assert_eq!(t.get(&"p").unwrap().priority(), Priority::Assertive);
    }

    #[test]
    fn a_promise_toast_dismissed_while_loading_stays_closed() {
        let mut t = toaster();
        t.add("p", Options::new("Saving").kind(Kind::Loading), 0.0);
        assert!(t.dismiss(&"p", Reason::Close, 1.0));
        let saved = Options::new("Saved").kind(Kind::Success);
        assert!(!t.update(&"p", saved, 2.0));
        assert!(t.toasts().is_empty());
    }

    #[test]
    fn a_shown_toast_closes_after_its_lifetime_at_the_wake_it_reports() {
        let mut t = toaster();
        t.add("a", Options::new("A").lifetime(secs(4)), 0.0);
        let _ = t.tick(0.1);
        assert_eq!(t.next_wake(), Some(4.0));
        assert_eq!(t.tick(3.999).closed, Vec::<&str>::new());
        assert_eq!(t.tick(4.0).closed, ["a"]);
        assert_eq!(t.next_wake(), None);
    }

    #[test]
    fn a_wake_at_a_time_that_is_not_a_round_sum_still_closes() {
        let mut t = toaster();
        t.add("a", Options::new("A").lifetime(secs(5)), 0.1);
        t.pause(Pause::Hover, 0.35);
        t.resume(Pause::Hover, 1.7);
        let _ = t.tick(1.7);
        let wake = t.next_wake().unwrap();
        assert_eq!(t.tick(wake).closed, ["a"]);
    }

    #[test]
    fn until_dismissed_never_closes() {
        let mut t = toaster();
        t.add(
            "a",
            Options::new("A").lifetime(Lifetime::UntilDismissed),
            0.0,
        );
        let _ = t.tick(0.1);
        assert_eq!(t.next_wake(), None);
        assert_eq!(t.tick(1e9).closed, Vec::<&str>::new());
        assert_eq!(t.remaining(&"a", 1e9), None);
    }

    #[test]
    fn a_pause_keeps_the_time_left_and_resuming_goes_on_from_it() {
        let mut t = toaster();
        t.add("a", Options::new("A").lifetime(secs(4)), 0.0);
        t.pause(Pause::Hover, 1.0);
        let _ = t.tick(11.0);
        assert_eq!(t.remaining(&"a", 11.0), Some(3.0));
        assert_eq!(keys(t.toasts()), ["a"]);
        t.resume(Pause::Hover, 11.0);
        assert_eq!(t.tick(13.999).closed, Vec::<&str>::new());
        assert_eq!(t.tick(14.0).closed, ["a"]);
    }

    #[test]
    fn pause_reasons_hold_on_their_own() {
        let mut t = toaster();
        t.add("a", Options::new("A").lifetime(secs(1)), 0.0);
        t.pause(Pause::Hover, 0.0);
        t.pause(Pause::WindowBlur, 0.0);
        t.resume(Pause::Hover, 0.0);
        assert_eq!(t.tick(5.0).closed, Vec::<&str>::new());
        t.resume(Pause::WindowBlur, 5.0);
        assert_eq!(t.tick(6.0).closed, ["a"]);
    }

    #[test]
    fn a_toast_pushed_out_of_view_waits_with_its_time() {
        let config = Config {
            max_visible: 1,
            ..Config::default()
        };
        let mut t = Toaster::new(config);
        t.add("a", Options::new("A").lifetime(secs(2)), 0.0);
        t.add("b", Options::new("B").lifetime(secs(2)), 0.5);
        assert_eq!(keys(t.shown()), ["b"]);
        assert_eq!(t.remaining(&"a", 2.0), Some(1.5));
        assert_eq!(t.tick(2.5).closed, ["b"]);
        assert_eq!(keys(t.shown()), ["a"]);
        assert_eq!(t.tick(3.999).closed, Vec::<&str>::new());
        assert_eq!(t.tick(4.0).closed, ["a"], "1.5 more from 2.5");
    }

    #[test]
    fn a_toast_that_shows_because_another_closed_counts_from_that_close() {
        let config = Config {
            max_visible: 1,
            ..Config::default()
        };
        let mut t = Toaster::new(config);
        t.add("a", Options::new("A").lifetime(secs(2)), 0.0);
        t.add("b", Options::new("B").lifetime(secs(1)), 0.0);
        assert_eq!(t.tick(10.0).closed, ["b", "a"], "b at 1, then a at 3");
    }

    #[test]
    fn an_update_starts_the_countdown_over() {
        let mut t = toaster();
        t.add("a", Options::new("A").lifetime(secs(1)), 0.0);
        let _ = t.tick(0.9);
        assert!(t.update(&"a", Options::new("A again"), 0.9));
        assert_eq!(t.tick(1.8).closed, Vec::<&str>::new());
        assert_eq!(t.tick(1.9).closed, ["a"]);
    }

    #[test]
    fn a_lifetime_changed_from_until_dismissed_to_a_duration_starts_counting() {
        let mut t = toaster();
        t.add(
            "a",
            Options::new("A").lifetime(Lifetime::UntilDismissed),
            0.0,
        );
        let _ = t.tick(10.0);
        assert!(t.update(&"a", Options::default().lifetime(secs(1)), 10.0));
        assert_eq!(t.tick(11.0).closed, ["a"]);
    }

    #[test]
    fn a_toast_is_read_once_its_batch_waits_a_tenth_of_a_second() {
        let mut t = toaster();
        t.add("a", Options::new("Saved").description("Just now"), 0.0);
        assert_eq!(t.tick(0.05).announce, []);
        assert_eq!(
            t.tick(0.1).announce,
            [said(Priority::Polite, "Saved. Just now")]
        );
        assert_eq!(t.tick(1.0).announce, [], "read once");
    }

    #[test]
    fn a_title_that_ends_a_sentence_gets_no_second_stop() {
        let mut t = toaster();
        t.add("a", Options::new("Saved.").description("Just now"), 0.0);
        t.add("b", Options::new("  Done?  "), 0.0);
        let tick = t.tick(0.1);
        assert_eq!(
            tick.announce,
            [said(Priority::Polite, "Done? Saved. Just now")]
        );
    }

    #[test]
    fn toasts_that_arrive_together_are_read_together_newest_first_assertive_first() {
        let mut t = toaster();
        t.add("a", Options::new("Saved"), 0.0);
        t.add("b", Options::new("Couldn't upload").kind(Kind::Error), 0.05);
        t.add("c", Options::new("Copied"), 0.1);
        assert_eq!(t.next_wake(), Some(0.2));
        assert_eq!(
            t.tick(0.2).announce,
            [
                said(Priority::Assertive, "Couldn't upload"),
                said(Priority::Polite, "Copied. Saved"),
            ]
        );
    }

    #[test]
    fn one_reading_joins_both_priorities_assertive_first() {
        let mut t = toaster();
        t.add("a", Options::new("Saved"), 0.0);
        t.add("b", Options::new("Couldn't upload").kind(Kind::Error), 0.0);
        let tick = t.tick(0.1);
        assert_eq!(
            tick.reading(),
            Some(said(Priority::Assertive, "Couldn't upload. Saved"))
        );
        t.add("c", Options::new("Copied!"), 1.0);
        assert_eq!(
            t.tick(1.1).reading(),
            Some(said(Priority::Polite, "Copied!"))
        );
        assert_eq!(t.tick(2.0).reading(), None);
    }

    #[test]
    fn a_batch_waits_no_more_than_four_tenths_from_its_first_toast() {
        let mut t = toaster();
        let mut now = 0.0;
        for key in ["a", "b", "c", "d", "e", "f"] {
            t.add(
                key,
                Options::new(key).lifetime(Lifetime::UntilDismissed),
                now,
            );
            now += 0.07;
        }
        assert_eq!(t.next_wake(), Some(0.4));
    }

    #[test]
    fn an_update_is_read_again_and_one_made_while_waiting_for_room_is_read_when_it_shows() {
        let config = Config {
            max_visible: 1,
            ..Config::default()
        };
        let mut t = Toaster::new(config);
        t.add("a", Options::new("Uploading"), 0.0);
        assert_eq!(t.tick(0.1).announce, [said(Priority::Polite, "Uploading")]);
        t.add("b", Options::new("Copied"), 1.0);
        assert_eq!(t.tick(1.1).announce, [said(Priority::Polite, "Copied")]);
        assert!(t.update(&"b", Options::new("Copied twice"), 1.5));
        assert!(t.update(&"a", Options::new("Uploading 50%"), 1.5));
        assert_eq!(
            t.tick(1.6).announce,
            [said(Priority::Polite, "Copied twice")]
        );
        assert!(t.dismiss(&"b", Reason::Close, 2.0));
        assert_eq!(
            t.tick(2.1).announce,
            [said(Priority::Polite, "Uploading 50%")]
        );
    }

    #[test]
    fn a_toast_pushed_back_before_its_batch_is_read_is_not_read_when_it_shows_again() {
        let config = Config {
            max_visible: 1,
            ..Config::default()
        };
        let mut t = Toaster::new(config);
        t.add("a", Options::new("Uploading"), 0.0);
        t.add("b", Options::new("Copied"), 0.0);
        assert_eq!(t.tick(0.1).announce, [said(Priority::Polite, "Copied")]);
        assert!(t.dismiss(&"b", Reason::Close, 1.0));
        assert_eq!(keys(t.shown()), ["a"]);
        assert_eq!(t.next_wake(), Some(6.0), "no reading waits");
        assert_eq!(t.tick(1.1).announce, []);
    }

    #[test]
    fn a_toast_closed_before_its_batch_is_read_is_not_read() {
        let mut t = toaster();
        t.add("a", Options::new("Saved"), 0.0);
        assert!(t.dismiss(&"a", Reason::Programmatic, 0.05));
        assert_eq!(t.tick(0.1).announce, []);
    }

    #[test]
    fn a_reading_and_a_close_in_one_millisecond_go_in_the_order_their_timers_were_set() {
        let mut t = toaster();
        let brief = Lifetime::For(Duration::from_millis(100));
        t.add("a", Options::new("Saved").lifetime(brief), 0.0);
        let tick = t.tick(0.1);
        assert_eq!(tick.closed, ["a"]);
        assert_eq!(
            tick.announce,
            [],
            "its countdown started before its batch waited"
        );
        t.pause(Pause::Hover, 1.0);
        let stays = Options::new("Copied").lifetime(Lifetime::UntilDismissed);
        t.add("b", stays, 1.0);
        t.add("c", Options::new("Saved").lifetime(brief), 1.0);
        t.resume(Pause::Hover, 1.0);
        let tick = t.tick(1.1);
        assert_eq!(
            tick.announce,
            [said(Priority::Polite, "Saved. Copied")],
            "c's countdown started after its batch waited"
        );
        assert_eq!(tick.closed, ["c"]);
    }

    #[test]
    fn a_toast_with_no_words_is_not_read() {
        let mut t = toaster();
        t.add("a", Options::default(), 0.0);
        assert_eq!(t.tick(0.1).announce, []);
    }

    #[test]
    fn focus_goes_to_the_next_shown_toast_else_the_one_before_else_back() {
        let mut t = toaster();
        for key in ["c", "b", "a"] {
            t.add(key, Options::new(key), 0.0);
        }
        assert_eq!(keys(t.shown()), ["a", "b", "c"]);
        assert_eq!(t.focus_after_close(&"b"), Some(&"c"));
        assert_eq!(t.focus_after_close(&"c"), Some(&"b"));
        assert!(t.dismiss(&"b", Reason::Close, 0.0));
        assert!(t.dismiss(&"c", Reason::Close, 0.0));
        assert_eq!(t.focus_after_close(&"a"), None);
    }

    #[test]
    fn the_stack_expands_while_the_pointer_or_focus_is_in_it() {
        let mut t = toaster();
        assert!(!t.expanded());
        t.pause(Pause::Hover, 0.0);
        assert!(t.expanded());
        t.resume(Pause::Hover, 0.0);
        t.pause(Pause::WindowBlur, 0.0);
        assert!(!t.expanded(), "a blurred window pauses without expanding");
        t.pause(Pause::Focus, 0.0);
        assert!(t.expanded());
        let always = Toaster::<u8>::new(Config {
            expanded: true,
            ..Config::default()
        });
        assert!(always.expanded());
    }

    #[test]
    fn a_lifetime_too_long_to_sleep_for_counts_u32_max_seconds() {
        let mut t = toaster();
        let now = 1_800_000_000.0;
        let forever = Lifetime::For(Duration::MAX);
        t.add("a", Options::new("A").lifetime(forever), now);
        let _ = t.tick(now + 0.1);
        let wake = t.next_wake().expect("a wake for its close");
        let wait = Duration::try_from_secs_f64(wake - now).expect("a wait a host can sleep for");
        assert_eq!(wait, Duration::from_secs(u32::MAX.into()));
        assert_eq!(t.tick(wake - 1.0).closed, Vec::<&str>::new());
        assert_eq!(t.tick(wake).closed, ["a"]);
    }

    #[test]
    fn a_change_to_the_queue_while_a_batch_waits_makes_it_wait_again() {
        let mut t = toaster();
        let stays = |title: &str| Options::new(title).lifetime(Lifetime::UntilDismissed);
        t.add("old", stays("Old"), 0.0);
        assert_eq!(t.tick(0.1).announce, [said(Priority::Polite, "Old")]);
        t.add("saved", stays("Saved"), 0.3);
        assert!(t.dismiss(&"old", Reason::Programmatic, 0.35));
        assert_eq!(
            t.tick(0.41).announce,
            [],
            "the close made it wait from 0.35"
        );
        t.add("copied", stays("Copied"), 0.41);
        assert_eq!(t.tick(0.5).announce, []);
        assert_eq!(
            t.tick(0.52).announce,
            [said(Priority::Polite, "Copied. Saved")]
        );
    }

    #[test]
    fn toasts_whose_time_ends_together_close_in_the_order_their_countdowns_started() {
        let mut t = toaster();
        let one_and_a_half = Lifetime::For(Duration::from_millis(1500));
        t.add("a", Options::new("A").lifetime(one_and_a_half), 0.0);
        t.add("b", Options::new("B").lifetime(secs(1)), 0.5);
        assert_eq!(t.tick(1.5).closed, ["a", "b"], "a started first");
        t.add("c", Options::new("C").lifetime(secs(2)), 2.0);
        t.add("d", Options::new("D").lifetime(secs(2)), 2.0);
        t.pause(Pause::Hover, 2.0);
        t.resume(Pause::Hover, 3.0);
        assert_eq!(
            t.tick(5.0).closed,
            ["d", "c"],
            "started together, newest first"
        );
    }

    #[test]
    fn a_late_tick_closes_on_time_but_reads_a_toast_added_since_no_sooner() {
        let config = Config {
            max_visible: 2,
            ..Config::default()
        };
        let mut t = Toaster::new(config);
        let stays = Options::new("Long").lifetime(Lifetime::UntilDismissed);
        t.add("long", stays, 0.0);
        t.add("short", Options::new("Short").lifetime(secs(1)), 0.0);
        let _ = t.tick(0.1);
        t.add("new", Options::new("New"), 1.25);
        assert!(t.update(&"long", Options::new("Long updated"), 1.25));
        assert_eq!(t.next_wake(), Some(1.0), "the close is overdue");
        let late = t.tick(1.25);
        assert_eq!(late.closed, ["short"]);
        assert_eq!(late.announce, [], "New waits 0.1 s from 1.25");
        assert_eq!(t.tick(1.3).announce, []);
        assert_eq!(
            t.tick(1.36).announce,
            [said(Priority::Polite, "New. Long updated")]
        );
        assert_eq!(t.remaining(&"new", 1.25), Some(5.0));
    }

    #[test]
    fn a_tick_that_closes_four_thousand_toasts_takes_well_under_ten_milliseconds() {
        let config = Config {
            max_visible: 1,
            duration: Duration::ZERO,
            ..Config::default()
        };
        let mut queued = Toaster::new(config);
        queued.pause(Pause::Hover, 0.0);
        for key in 0..4000 {
            queued.add(key, Options::new("Saved"), 0.0);
        }
        queued.resume(Pause::Hover, 0.0);
        let mut took = Duration::MAX;
        for _ in 0..5 {
            let mut t = queued.clone();
            let started = std::time::Instant::now();
            let tick = t.tick(0.0);
            took = took.min(started.elapsed());
            assert!(tick.closed.into_iter().eq((0..4000).rev()));
            assert!(t.toasts().is_empty());
        }
        assert!(took < Duration::from_millis(10), "{took:?}");
    }

    fn timed(title: &str, millis: u64) -> Options {
        Options::new(title).lifetime(Lifetime::For(Duration::from_millis(millis)))
    }

    #[test]
    fn a_late_add_closes_an_overdue_toast_first_and_the_next_tick_returns_it() {
        let mut t = Toaster::new(Config {
            max_visible: 1,
            ..Config::default()
        });
        t.add("old", timed("Old", 1000), 0.0);
        let _ = t.tick(0.1);
        t.add("new", Options::new("New"), 1.25);
        assert_eq!(t.next_wake(), Some(1.0), "the close waits to be returned");
        assert_eq!(keys(t.toasts()), ["new"]);
        assert_eq!(t.tick(1.25).closed, ["old"]);
        assert_eq!(t.remaining(&"new", 1.25), Some(5.0));
    }

    #[test]
    fn a_late_add_closes_the_same_toasts_in_the_same_order_as_ticks_on_time() {
        let toasts = |t: &mut Toaster<&'static str>| {
            t.add("a", timed("A", 250), 0.0);
            t.add("b", timed("B", 1000), 0.0);
            t.add("c", timed("C", 1500), 0.0);
            t.add("d", timed("D", 500), 0.0);
            let _ = t.tick(0.1);
        };
        let mut on_time = toaster();
        toasts(&mut on_time);
        let closed: Vec<&str> = [0.5, 0.75, 1.0]
            .into_iter()
            .flat_map(|at| on_time.tick(at).closed)
            .collect();
        assert_eq!(closed, ["d", "a", "b"], "a shows at 0.5 and ends at 0.75");
        let mut late = toaster();
        toasts(&mut late);
        late.add("new", Options::new("New"), 1.25);
        assert_eq!(late.tick(1.25).closed, closed);
    }

    #[test]
    fn a_late_add_reads_the_waiting_batch_at_its_time_and_the_new_toast_a_tenth_later() {
        let mut t = toaster();
        let stays = |title: &str| Options::new(title).lifetime(Lifetime::UntilDismissed);
        t.add("old", stays("Old"), 0.0);
        t.add("new", stays("New"), 0.5);
        assert_eq!(t.tick(0.5).announce, [said(Priority::Polite, "Old")]);
        assert_eq!(t.next_wake(), Some(0.6));
        assert_eq!(t.tick(0.6).announce, [said(Priority::Polite, "New")]);
    }

    #[test]
    fn every_call_that_takes_now_catches_up_on_what_came_due_before_its_millisecond() {
        type Call = fn(&mut Toaster<&'static str>, f64);
        let calls: [(&str, Call); 6] = [
            ("add", |t, now| t.add("new", Options::new("New"), now)),
            ("update", |t, now| {
                assert!(t.update(&"other", Options::new("Changed"), now));
            }),
            ("dismiss", |t, now| {
                assert!(
                    !t.dismiss(&"old", Reason::Programmatic, now),
                    "it timed out"
                );
            }),
            ("dismiss_all", |t, now| {
                assert_eq!(t.dismiss_all(now), ["other"])
            }),
            ("pause", |t, now| t.pause(Pause::Hover, now)),
            ("resume", |t, now| t.resume(Pause::Hover, now)),
        ];
        for (name, call) in calls {
            let mut t = toaster();
            t.add("old", timed("Old", 1000), 0.0);
            t.add(
                "other",
                Options::new("Other").lifetime(Lifetime::UntilDismissed),
                0.0,
            );
            let _ = t.tick(0.1);
            call(&mut t, 1.25);
            assert!(t.get(&"old").is_none(), "{name}");
            assert_eq!(t.next_wake(), Some(1.0), "{name}");
            assert_eq!(t.tick(1.25).closed, ["old"], "{name}");
        }
        let mut t = toaster();
        t.add("now", timed("Now", 0), 1.0);
        t.pause(Pause::Hover, 1.0);
        let closed = t.tick(1.0).closed;
        assert_eq!(closed, Vec::<&str>::new(), "the pause came first");
        assert_eq!(t.remaining(&"now", 1.0), Some(0.0));
    }

    #[test]
    fn deadlines_in_the_same_millisecond_close_in_the_order_their_countdowns_started() {
        let mut t = toaster();
        t.add("a", timed("A", 200), 1000.1);
        t.add("b", timed("B", 150), 1000.15);
        let (a, b): (f64, f64) = (1000.1 + 0.2, 1000.15 + 0.15);
        assert_ne!(a, b, "the sums round apart");
        let _ = t.tick(1000.25);
        assert_eq!(t.next_wake(), Some(a.min(b)), "the exact end");
        assert_eq!(t.tick(a.min(b)).closed, ["a", "b"]);
    }

    #[test]
    fn a_pause_in_the_millisecond_a_toast_ends_keeps_no_time_and_it_closes_on_resuming() {
        let mut t = toaster();
        t.add("a", timed("A", 1000), 0.0);
        let _ = t.tick(0.1);
        t.pause(Pause::Hover, 1.0002);
        assert_eq!(t.remaining(&"a", 1.0002), Some(0.0));
        t.resume(Pause::Hover, 2.0);
        assert_eq!(t.next_wake(), Some(2.0));
        assert_eq!(t.tick(2.0).closed, ["a"]);
    }

    #[test]
    fn catch_up_returns_at_once_what_came_due_before_nows_millisecond() {
        let mut t = toaster();
        t.add("a", timed("Saved", 1000), 0.0);
        let caught = t.catch_up(1.25);
        assert_eq!(caught.closed, ["a"]);
        assert_eq!(caught.announce, [said(Priority::Polite, "Saved")]);
        assert_eq!(t.next_wake(), None, "nothing waits to be returned");
        t.add("a", timed("Saved again", 1000), 1.25);
        assert_eq!(t.tick(1.35).closed, Vec::<&str>::new());
        assert_eq!(
            t.tick(2.25).closed,
            ["a"],
            "the new toast keyed a lives its own time"
        );
        t.add("b", timed("Copied", 1000), 3.0);
        t.add("c", timed("Now", 0), 4.0);
        let caught = t.catch_up(4.0);
        assert_eq!(
            caught.closed,
            Vec::<&str>::new(),
            "b ends in 4.0's own millisecond"
        );
        assert_eq!(
            caught.announce,
            [said(Priority::Polite, "Copied")],
            "the add read it at 3.1"
        );
        assert_eq!(t.tick(4.0).closed, ["b", "c"]);
    }
}
