//! Keeps a story's own timers running in a window that rests. When a shown window rests, a due
//! timer runs only the app's poll, never the open story's, and spends the deadline either way.
//! So without help a replay stalls after its first step, the tree's shared drive never loads,
//! and a tooltip never opens under a still pointer. The ticker is a thread that wakes the
//! window every 50 ms while the stage is active, and a wake from another thread draws a whole
//! frame, which runs the story's poll and its due steps.
//!
//! The stage is active until a deadline. Input extends it to two seconds past the input, and
//! R extends it past its script's last step. Past the deadline the thread parks and calls
//! nothing, so a resting gallery costs nothing. Tests and headless runs start no ticker, and
//! their deadlines go unread.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread::Thread;
use std::time::{Duration, Instant};

/// How often the window is woken while the stage is active.
const TICK: Duration = Duration::from_millis(50);

/// How long input keeps the stage active: longer than any timer a story starts from a key or
/// a pointer move, such as the tree's load (0.8 s) or a tooltip's delay (0.6 s).
pub const AFTER_INPUT: f64 = 2.0;

/// The deadline, in microseconds since `epoch`.
static ACTIVE_UNTIL: AtomicU64 = AtomicU64::new(0);
static TICKER: OnceLock<Thread> = OnceLock::new();

fn epoch() -> Instant {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    *EPOCH.get_or_init(Instant::now)
}

fn now() -> u64 {
    epoch().elapsed().as_micros() as u64
}

/// Keeps the stage active for `secs` from now, or as long as it already was.
pub fn keep_awake(secs: f64) {
    ACTIVE_UNTIL.fetch_max(now() + (secs * 1e6) as u64, Ordering::Relaxed);
    if let Some(ticker) = TICKER.get() {
        ticker.unpark();
    }
}

/// Starts the ticker, once per process: `wake` runs every tick while the stage is active.
pub fn start(wake: impl Fn() + Send + 'static) {
    TICKER.get_or_init(|| {
        std::thread::Builder::new()
            .name("gallery-ticker".into())
            .spawn(move || {
                loop {
                    if now() < ACTIVE_UNTIL.load(Ordering::Relaxed) {
                        wake();
                        std::thread::sleep(TICK);
                    } else {
                        // `keep_awake` unparks it. An unpark before the park makes the park
                        // return at once, so no request is lost.
                        std::thread::park();
                    }
                }
            })
            .expect("the ticker's thread starts")
            .thread()
            .clone()
    });
}
