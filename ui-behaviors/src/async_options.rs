//! Options loaded for the typed text, like a search on a server. A load starts once typing
//! pauses, one request runs at a time, and a result lands only if its request is still the
//! current one. The items already loaded stay while the next load runs. Pages after the first
//! append to them.
//!
//! The machine holds the items and the request tokens. The host runs each [`Request`] the
//! machine hands back and returns its result through [`AsyncOptions::finish`] with the
//! request's [`RequestId`]. Time is an input: [`AsyncOptions::set_query`] takes `now`, the load
//! starts at the first [`AsyncOptions::tick`] that reaches `now` plus the pause, and
//! [`AsyncOptions::next_wake`] says when that is. A combobox with
//! [`Filter::Off`](crate::combobox::Filter::Off) lists [`AsyncOptions::items`] and hands its
//! [`filter_query`](crate::Combobox::filter_query) to [`AsyncOptions::set_query`]. A select
//! lists the items of a load the app starts with [`AsyncOptions::reload`].
//!
//! Ported from vercel's `createAsyncOptions`
//! (`packages/core/src/foundation/lists/async-options.ts`). These choices differ:
//!
//! - Vercel's timer fires on its own. Here the host calls [`AsyncOptions::tick`].
//! - Vercel aborts a replaced request's `AbortSignal` and ignores what it resolves to. Here the
//!   [`Outcome`] names the request to stop in [`Outcome::abort`], and
//!   [`AsyncOptions::finish`] refuses the result of any request that is not the current one.
//! - Vercel calls its listeners after every change. Here each call returns an [`Outcome`] whose
//!   [`Outcome::changed`] says whether what a view reads changed.
//! - Vercel's `immediate` option loads the first text at creation. Here the app calls
//!   [`AsyncOptions::reload`] after [`AsyncOptions::new`], which starts the same load.
//! - Vercel's loader returns a bare array for a last page, and an empty last page for a value
//!   that is neither an array nor `{ items }`. Here every load ends with a [`Page`], and an
//!   empty last page is `Page { items: Vec::new(), has_more: false }`.
//! - The minimum length counts `char`s of the trimmed text. Vercel counts UTF-16 code units,
//!   so an emoji counts once here and twice in vercel. Both trim the spaces JavaScript's `trim`
//!   removes, U+FEFF among them and U+0085 not.
//! - Different text resets the page [`AsyncOptions::load_more`] asks for to the first page.
//!   Vercel resets it only when a request starts, so its `loadMore` after `cancel` during the
//!   pause asks for the old text's next page with the new text and appends it to the old
//!   text's items.
//!
//! Each call costs O(1) plus the text and items it copies or drops: [`AsyncOptions::set_query`]
//! compares and copies the text, a started [`Request`] copies the query, the minimum length
//! reads at most that many `char`s past the trimmed spaces, a first page or text shorter than
//! the minimum drops the old items, and [`AsyncOptions::finish`] moves the page's items in.
//!
//! # Example
//!
//! ```
//! use std::time::Duration;
//! use ui_behaviors::async_options::{AsyncOptions, Config, Page, Status};
//!
//! let config = Config { debounce: Duration::from_millis(200), min_length: 0 };
//! let mut movies: AsyncOptions<&str, String> = AsyncOptions::new("", config);
//!
//! let typed = movies.set_query("the", false, 0.0);
//! assert_eq!(typed.start, None);
//! assert_eq!(movies.status(), Status::Loading);
//! assert_eq!(movies.next_wake(), Some(0.2));
//!
//! let request = movies.tick(0.2).start.expect("the pause ended");
//! assert_eq!((request.query.as_str(), request.page), ("the", 0));
//!
//! let page = Page { items: vec!["The Matrix"], has_more: false };
//! assert!(movies.finish(request.id, Ok(page)));
//! assert_eq!(movies.items(), ["The Matrix"]);
//! assert_eq!(movies.status(), Status::Idle);
//! ```

use std::borrow::Cow;
use std::time::Duration;

use crate::{Collection, Item, RowKind};

/// One request's token. Tokens come from the process-wide counter the tree's loads use, so no
/// two requests share one and a stale result can't pass for the current one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RequestId(u64);

/// The host's work: load `page` of the options for `query`, then hand the result to
/// [`AsyncOptions::finish`] with `id`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    /// The request's token.
    pub id: RequestId,
    /// The text to load options for, as typed, spaces included.
    pub query: String,
    /// Which page to load: 0 first, then 1, 2 and on from [`AsyncOptions::load_more`].
    pub page: usize,
}

/// What one load brought.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page<T> {
    /// The page's items. The first page replaces the items, and a later one appends to them.
    pub items: Vec<T>,
    /// Whether [`AsyncOptions::load_more`] has another page to load.
    pub has_more: bool,
}

/// Whether options are loading, loaded or failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// No load waits or runs, and the last one did not fail.
    Idle,
    /// A load waits for typing to pause, or runs.
    Loading,
    /// The last load failed. [`AsyncOptions::error`] holds why.
    Error,
}

/// When loads start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    /// How long typing must pause before a load starts. Default: 200 ms, as in vercel. A pause
    /// longer than `u32::MAX` seconds, about 136 years, waits that long, so the deadline minus
    /// `now` always fits a `Duration` a host can sleep for.
    pub debounce: Duration,
    /// How many `char`s the text needs, trimmed as JavaScript's `trim` trims it, before anything
    /// loads. Shorter text clears the items and loads nothing. Default: 0.
    pub min_length: usize,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            debounce: Duration::from_millis(200),
            min_length: 0,
        }
    }
}

/// What one call did.
#[must_use = "run `start`, stop `abort`, and redraw on `changed`"]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// A request to run now.
    pub start: Option<Request>,
    /// A request the call replaced or cancelled. Stopping it saves work; its result is refused
    /// either way.
    pub abort: Option<RequestId>,
    /// What a view reads changed: the query, the items, the status or whether more pages
    /// follow.
    pub changed: bool,
}

impl Outcome {
    const NOTHING: Outcome = Outcome {
        start: None,
        abort: None,
        changed: false,
    };
}

#[derive(Clone, Debug)]
enum Phase<E> {
    Idle,
    Waiting { first_page_loads_at: f64 },
    InFlight { id: RequestId, page: usize },
    Failed(E),
}

/// Options loaded for a text, the latest text's first. `T` is one option, and `E` is why a
/// load failed.
#[derive(Clone, Debug)]
pub struct AsyncOptions<T, E> {
    config: Config,
    query: String,
    items: Vec<T>,
    /// The text whose first page the items are.
    items_for: String,
    phase: Phase<E>,
    has_more: bool,
    next_page: usize,
}

impl<T, E> AsyncOptions<T, E> {
    /// No items, nothing loading, for `query`. Call [`AsyncOptions::reload`] to load it now.
    pub fn new(query: impl Into<String>, config: Config) -> Self {
        AsyncOptions {
            config,
            query: query.into(),
            items: Vec::new(),
            items_for: String::new(),
            phase: Phase::Idle,
            has_more: false,
            next_page: 0,
        }
    }

    /// The text the items are for, or are loading for.
    pub fn query(&self) -> &str {
        &self.query
    }

    /// The loaded items. The previous ones stay while the next load runs and after it fails.
    pub fn items(&self) -> &[T] {
        &self.items
    }

    /// Whether a load waits or runs, or the last one failed.
    pub fn status(&self) -> Status {
        match self.phase {
            Phase::Idle => Status::Idle,
            Phase::Waiting { .. } | Phase::InFlight { .. } => Status::Loading,
            Phase::Failed(_) => Status::Error,
        }
    }

    /// Why the last load failed, while [`AsyncOptions::status`] is [`Status::Error`].
    pub fn error(&self) -> Option<&E> {
        match &self.phase {
            Phase::Failed(error) => Some(error),
            _ => None,
        }
    }

    /// Whether [`AsyncOptions::load_more`] has another page to load.
    pub fn has_more(&self) -> bool {
        self.has_more
    }

    /// When the host must call [`AsyncOptions::tick`]: the end of typing's pause, while a load
    /// waits for it. The time rounds to whole nanoseconds, so text typed at 0.1 with a 200 ms
    /// pause wakes at 0.3. A tick at this time, or less than a microsecond before it, starts
    /// the load. An `f64` near epoch seconds (1.8e9) holds a time to a quarter microsecond,
    /// so a clock that reads the end of the pause with its last bit rounded still starts it.
    pub fn next_wake(&self) -> Option<f64> {
        match self.phase {
            Phase::Waiting {
                first_page_loads_at,
            } => Some(first_page_loads_at),
            _ => None,
        }
    }

    /// New text: its first page loads once typing pauses, and a load still running is
    /// replaced. The status reads loading from now on, so a view shows no "no match" for the
    /// old items. Text an input method is still composing (`composing`) changes nothing until
    /// it is committed. The same text while a load waits or runs changes nothing. Text shorter
    /// than [`Config::min_length`] clears the items and loads nothing.
    pub fn set_query(&mut self, text: &str, composing: bool, now: f64) -> Outcome {
        let busy = matches!(self.phase, Phase::Waiting { .. } | Phase::InFlight { .. });
        if composing || (text == self.query && busy) {
            return Outcome::NOTHING;
        }
        let new_text = text != self.query;
        if new_text {
            text.clone_into(&mut self.query);
        }
        if self.too_short(text) {
            let mut out = self.clear();
            out.changed |= new_text;
            return out;
        }
        let abort = self.stop_and_take_in_flight();
        if new_text {
            self.next_page = 0;
        }
        let pause = self.config.debounce.min(LONGEST_PAUSE);
        self.phase = Phase::Waiting {
            first_page_loads_at: (nanos(now) + pause.as_nanos() as f64) / 1e9,
        };
        Outcome {
            start: None,
            abort,
            changed: true,
        }
    }

    /// The clock reached `now`: starts the first page's load once typing's pause has ended.
    pub fn tick(&mut self, now: f64) -> Outcome {
        match self.phase {
            Phase::Waiting {
                first_page_loads_at,
            } if now >= first_page_loads_at - EARLIEST_TICK => self.run(0),
            _ => Outcome::NOTHING,
        }
    }

    /// Loads the current text's first page now, replacing any load that waits or runs. The
    /// items stay until it lands.
    pub fn reload(&mut self) -> Outcome {
        self.run(0)
    }

    /// Loads the next page, to append, when the last page said more follow and nothing waits
    /// or runs. After a page failed or was cancelled it asks for that page again.
    pub fn load_more(&mut self) -> Outcome {
        if self.status() == Status::Loading || !self.has_more {
            return Outcome::NOTHING;
        }
        self.run(self.next_page)
    }

    /// Stops the load that waits or runs. The items stay, and a failure stays failed.
    pub fn cancel(&mut self) -> Outcome {
        let loading = self.status() == Status::Loading;
        let abort = self.stop_and_take_in_flight();
        Outcome {
            start: None,
            abort,
            changed: loading,
        }
    }

    /// A request ended. Its result lands only if `id` is the request running now: the first
    /// page replaces the items, a later one appends to them, and an error keeps them. Whether
    /// it landed: a request that was replaced, cancelled or already ended changes nothing.
    pub fn finish(&mut self, id: RequestId, result: Result<Page<T>, E>) -> bool {
        let Phase::InFlight { id: current, page } = self.phase else {
            return false;
        };
        if id != current {
            return false;
        }
        match result {
            Ok(Page { items, has_more }) => {
                if page == 0 {
                    self.items = items;
                    self.items_for.clone_from(&self.query);
                } else {
                    self.items.extend(items);
                }
                self.has_more = has_more;
                self.next_page = page + 1;
                self.phase = Phase::Idle;
            }
            Err(error) => self.phase = Phase::Failed(error),
        }
        true
    }

    fn too_short(&self, text: &str) -> bool {
        let min = self.config.min_length;
        javascript_trim(text).chars().take(min).count() < min
    }

    fn stop_and_take_in_flight(&mut self) -> Option<RequestId> {
        match self.phase {
            Phase::InFlight { id, .. } => {
                self.phase = Phase::Idle;
                Some(id)
            }
            Phase::Waiting { .. } => {
                self.phase = Phase::Idle;
                None
            }
            _ => None,
        }
    }

    fn clear(&mut self) -> Outcome {
        let idle = matches!(self.phase, Phase::Idle);
        let changed = !idle || self.has_more || !self.items.is_empty();
        let abort = self.stop_and_take_in_flight();
        self.items.clear();
        self.phase = Phase::Idle;
        self.has_more = false;
        Outcome {
            start: None,
            abort,
            changed,
        }
    }

    fn run(&mut self, page: usize) -> Outcome {
        if self.too_short(&self.query) {
            return self.clear();
        }
        let changed = self.status() != Status::Loading;
        let abort = self.stop_and_take_in_flight();
        let id = RequestId(crate::token::mint());
        self.next_page = page;
        self.phase = Phase::InFlight { id, page };
        Outcome {
            start: Some(Request {
                id,
                query: self.query.clone(),
                page,
            }),
            abort,
            changed,
        }
    }
}

/// `text` without the spaces JavaScript's `trim` removes from its ends: those `str::trim`
/// removes but U+0085, and U+FEFF besides. [`Config::min_length`] counts the `char`s it
/// leaves. Vercel's kit reads text it leaves empty as no text typed.
pub fn javascript_trim(text: &str) -> &str {
    text.trim_matches(javascript_space)
}

pub(crate) fn javascript_space(c: char) -> bool {
    c == '\u{FEFF}' || (c.is_whitespace() && c != '\u{85}')
}

const LONGEST_PAUSE: Duration = Duration::from_secs(u32::MAX as u64);

/// How long before the end of the pause a tick still starts the load. The end of the pause
/// and the clock each round to the nearest `f64`, and near epoch seconds two `f64`s lie a
/// quarter microsecond apart, so a tick that reads the end of the pause may fall short of it.
const EARLIEST_TICK: f64 = 1e-6;

/// `seconds` in whole nanoseconds, a `Duration`'s unit. Seconds as `f64` miss the decimal they
/// stand for: 0.1 plus 0.2 is 0.30000000000000004, and 0.035 plus 0.2 is above 0.235.
fn nanos(seconds: f64) -> f64 {
    (seconds * 1e9).round()
}

/// The loaded items as a list's rows, so a widget lists them as they are.
impl<T: Item, E> Collection for AsyncOptions<T, E> {
    type Key = T::Key;

    fn len(&self) -> usize {
        self.items.len()
    }

    fn key(&self, index: usize) -> T::Key {
        self.items[index].key()
    }

    fn label(&self, index: usize) -> Cow<'_, str> {
        Cow::Borrowed(self.items[index].label())
    }

    fn disabled(&self, index: usize) -> bool {
        self.items[index].disabled()
    }

    fn row_kind(&self, index: usize) -> RowKind {
        self.items[index].row_kind()
    }

    /// The items stay while a new text's first page loads, and after it failed: they answer
    /// the earlier text then.
    fn is_stale(&self) -> bool {
        !self.items.is_empty() && self.items_for != self.query
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Options = AsyncOptions<String, &'static str>;

    fn options(debounce_ms: u64, min_length: usize) -> Options {
        let debounce = Duration::from_millis(debounce_ms);
        AsyncOptions::new(
            "",
            Config {
                debounce,
                min_length,
            },
        )
    }

    fn page(items: &[&str], has_more: bool) -> Page<String> {
        let items = items.iter().map(|item| (*item).to_owned()).collect();
        Page { items, has_more }
    }

    fn started(out: Outcome) -> Request {
        out.start.expect("a request starts")
    }

    fn paged(request: &Request) -> Page<String> {
        page(&[&format!("{}-{}", request.query, request.page)], true)
    }

    #[test]
    fn typing_loads_nothing_until_the_pause_ends() {
        let mut o = options(200, 0);
        let out = o.set_query("the", false, 1.0);
        assert_eq!((out.start, out.changed), (None, true));
        assert_eq!(o.status(), Status::Loading);
        assert_eq!(o.next_wake(), Some(1.2));
        assert_eq!(o.tick(1.199).start, None, "not before the pause ends");
        let request = started(o.tick(1.2));
        assert_eq!((request.query.as_str(), request.page), ("the", 0));
        assert_eq!(o.next_wake(), None);
    }

    #[test]
    fn each_edit_restarts_the_pause() {
        let mut o = options(200, 0);
        let _ = o.set_query("t", false, 0.0);
        let _ = o.set_query("th", false, 0.1);
        assert_eq!(o.tick(0.25).start, None, "0.2 s after the first edit only");
        assert_eq!(o.next_wake(), Some(0.3), "200 ms after the last edit");
        let request = started(o.tick(0.3));
        assert_eq!(request.query, "th");
    }

    #[test]
    fn the_load_starts_on_the_millisecond_the_pause_ends() {
        let mut o = options(200, 0);
        for typed in 0..100_000_u32 {
            let now = f64::from(typed) / 1000.0;
            let _ = o.set_query(&typed.to_string(), false, now);
            let early = o.tick(f64::from(typed + 199) / 1000.0);
            assert_eq!(early.start, None, "typed at {now}");
            let request = o.tick(f64::from(typed + 200) / 1000.0).start;
            assert_eq!(
                request.map(|r| r.query),
                Some(typed.to_string()),
                "typed at {now}"
            );
        }
    }

    #[test]
    fn the_load_starts_twelve_sixtieths_after_typing_with_a_200_ms_pause() {
        let mut o = options(200, 0);
        for frame in 0..100_000_u32 {
            let _ = o.set_query(&frame.to_string(), false, f64::from(frame) / 60.0);
            let at = o.next_wake().expect("a wake for the pause");
            assert_eq!(o.tick(f64::from(frame + 11) / 60.0).start, None);
            assert!(
                o.tick(f64::from(frame + 12) / 60.0).start.is_some(),
                "{frame}"
            );
            let _ = o.set_query(&format!("{frame}+"), false, f64::from(frame) / 60.0);
            assert!(o.tick(at).start.is_some(), "at the wake it asked for");
        }
    }

    #[test]
    fn the_load_starts_on_the_millisecond_the_pause_ends_on_an_epoch_clock() {
        let mut o = options(200, 0);
        let epoch_ms = 1_700_000_000_000_u64;
        for typed in epoch_ms..epoch_ms + 100_000 {
            let seconds = |ms: u64| ms as f64 / 1000.0;
            let _ = o.set_query(&typed.to_string(), false, seconds(typed));
            assert_eq!(
                o.tick(seconds(typed + 199)).start,
                None,
                "typed at {typed} ms"
            );
            let request = o.tick(seconds(typed + 200)).start;
            assert!(request.is_some(), "typed at {typed} ms");
        }
    }

    #[test]
    fn the_load_starts_twelve_sixtieths_after_typing_on_a_clock_that_ran_for_months() {
        let mut o = options(200, 0);
        let months = 600_000_000_u32;
        for frame in months..months + 100_000 {
            let _ = o.set_query(&frame.to_string(), false, f64::from(frame) / 60.0);
            let at = o.next_wake().expect("a wake for the pause");
            assert_eq!(o.tick(f64::from(frame + 11) / 60.0).start, None);
            let twelfth = o.tick(f64::from(frame + 12) / 60.0);
            assert!(twelfth.start.is_some(), "typed on frame {frame}");
            let _ = o.set_query(&format!("{frame}+"), false, f64::from(frame) / 60.0);
            assert!(o.tick(at).start.is_some(), "at the wake it asked for");
        }
    }

    #[test]
    fn the_longest_debounce_still_ends_at_a_time_a_host_can_wait_for() {
        let config = Config {
            debounce: Duration::MAX,
            min_length: 0,
        };
        let mut o: Options = AsyncOptions::new("", config);
        let _ = o.set_query("a", false, 7.0);
        let at = o.next_wake().expect("a wake for the pause");
        let wait = Duration::try_from_secs_f64(at - 7.0).expect("a wait that fits a Duration");
        assert_eq!(wait, Duration::from_secs(u64::from(u32::MAX)));
        assert_eq!(o.tick(at - 1.0).start, None);
        assert!(o.tick(at).start.is_some());
    }

    #[test]
    fn the_items_stay_while_the_next_load_runs_and_a_result_replaces_them() {
        let mut o = options(0, 0);
        let _ = o.set_query("a", false, 0.0);
        let first = started(o.tick(0.0));
        assert!(o.finish(first.id, Ok(page(&["Apple", "Banana"], false))));
        assert_eq!(o.items(), ["Apple", "Banana"]);
        let _ = o.set_query("ap", false, 1.0);
        assert_eq!(o.items(), ["Apple", "Banana"]);
        assert_eq!(o.status(), Status::Loading);
        let second = started(o.tick(1.0));
        assert!(o.finish(second.id, Ok(page(&["Apple"], false))));
        assert_eq!(o.items(), ["Apple"]);
        assert_eq!(o.status(), Status::Idle);
    }

    #[test]
    fn a_result_that_lands_after_a_newer_one_is_dropped() {
        let mut o = options(0, 0);
        let _ = o.set_query("a", false, 0.0);
        let old = started(o.tick(0.0));
        let out = o.set_query("ap", false, 0.1);
        assert_eq!(out.abort, Some(old.id), "new text stops the old request");
        let new = started(o.tick(0.1));
        assert_ne!(old.id, new.id);
        assert!(o.finish(new.id, Ok(page(&["Apple"], false))));
        assert!(!o.finish(old.id, Ok(page(&["Apple", "Avocado"], false))));
        assert_eq!(o.items(), ["Apple"]);
        assert_eq!(o.status(), Status::Idle);
    }

    #[test]
    fn a_result_that_lands_before_the_current_one_is_dropped() {
        let mut o = options(0, 0);
        let _ = o.set_query("a", false, 0.0);
        let old = started(o.tick(0.0));
        let _ = o.set_query("ap", false, 0.1);
        assert!(
            !o.finish(old.id, Ok(page(&["Avocado"], false))),
            "while the new text waits"
        );
        let new = started(o.tick(0.1));
        assert!(
            !o.finish(old.id, Ok(page(&["Avocado"], false))),
            "while it runs"
        );
        assert!(o.items().is_empty());
        assert_eq!(o.status(), Status::Loading);
        assert!(o.finish(new.id, Ok(page(&["Apple"], false))));
        assert!(
            !o.finish(new.id, Ok(page(&["Apricot"], false))),
            "only once"
        );
        assert_eq!(o.items(), ["Apple"]);
    }

    #[test]
    fn the_same_text_while_a_load_waits_or_runs_changes_nothing() {
        let mut o = options(200, 0);
        let _ = o.set_query("a", false, 0.0);
        assert_eq!(o.set_query("a", false, 0.1), Outcome::NOTHING);
        assert_eq!(o.next_wake(), Some(0.2), "the pause doesn't restart");
        let request = started(o.tick(0.2));
        assert_eq!(o.set_query("a", false, 0.3), Outcome::NOTHING);
        assert!(o.finish(request.id, Ok(page(&["Apple"], false))));
    }

    #[test]
    fn text_an_input_method_is_still_composing_loads_once_its_committed() {
        let mut o = options(0, 0);
        assert_eq!(o.set_query("とうk", true, 0.0), Outcome::NOTHING);
        assert_eq!(o.set_query("東京", true, 0.0), Outcome::NOTHING);
        assert_eq!(o.tick(0.01).start, None);
        assert_eq!(o.status(), Status::Idle);
        let _ = o.set_query("東京", false, 0.01);
        let request = started(o.tick(0.02));
        assert_eq!(request.query, "東京");
    }

    #[test]
    fn an_empty_page_leaves_no_items_and_stops_loading() {
        let mut o = options(0, 0);
        let _ = o.set_query("pa", false, 0.0);
        let request = started(o.tick(0.0));
        assert!(o.finish(request.id, Ok(page(&[], false))));
        assert_eq!(o.status(), Status::Idle);
        assert!(o.items().is_empty());
        assert!(!o.has_more());
    }

    #[test]
    fn load_more_after_a_failed_or_cancelled_page_asks_for_that_page_again() {
        let mut o = options(0, 0);
        let _ = o.set_query("x", false, 0.0);
        let first = started(o.tick(0.0));
        assert!(o.finish(first.id, Ok(paged(&first))));
        let failing = started(o.load_more());
        assert_eq!(failing.page, 1);
        assert!(o.finish(failing.id, Err("offline")));
        assert_eq!(o.status(), Status::Error);
        assert_eq!(o.error(), Some(&"offline"));
        let again = started(o.load_more());
        assert_eq!(again.page, 1);
        assert!(o.finish(again.id, Ok(paged(&again))));
        assert_eq!(o.items(), ["x-0", "x-1"]);
        let cancelled = started(o.load_more());
        let out = o.cancel();
        assert_eq!((out.abort, out.changed), (Some(cancelled.id), true));
        assert_eq!(o.status(), Status::Idle);
        let third = started(o.load_more());
        assert_eq!(third.page, 2);
        assert!(!o.finish(cancelled.id, Ok(paged(&cancelled))));
        assert!(o.finish(third.id, Ok(paged(&third))));
        assert_eq!(o.items(), ["x-0", "x-1", "x-2"]);
    }

    #[test]
    fn load_more_after_a_failed_first_page_for_new_text_loads_that_texts_first_page() {
        let mut o = options(0, 0);
        let _ = o.set_query("x", false, 0.0);
        let first = started(o.tick(0.0));
        assert!(o.finish(first.id, Ok(paged(&first))));
        let second = started(o.load_more());
        assert!(o.finish(second.id, Ok(paged(&second))));
        let _ = o.set_query("y", false, 1.0);
        let failing = started(o.tick(1.0));
        assert!(o.finish(failing.id, Err("offline")));
        assert_eq!(o.status(), Status::Error);
        assert_eq!(o.items(), ["x-0", "x-1"], "a failure keeps the items");
        let retry = started(o.load_more());
        assert_eq!((retry.query.as_str(), retry.page), ("y", 0));
        assert!(o.finish(retry.id, Ok(paged(&retry))));
        assert_eq!(o.items(), ["y-0"]);
    }

    #[test]
    fn load_more_after_a_cancelled_pause_for_the_same_text_asks_for_the_next_page() {
        let mut o = options(0, 0);
        let first = started(o.reload());
        assert!(o.finish(first.id, Ok(paged(&first))));
        let _ = o.set_query("", false, 1.0);
        let _ = o.cancel();
        let next = started(o.load_more());
        assert_eq!((next.query.as_str(), next.page), ("", 1));
        assert!(o.finish(next.id, Ok(paged(&next))));
        assert_eq!(o.items(), ["-0", "-1"]);
    }

    #[test]
    fn load_more_after_a_cancelled_pause_for_new_text_asks_for_its_first_page() {
        let mut o = options(0, 0);
        let _ = o.set_query("x", false, 0.0);
        let first = started(o.tick(0.0));
        assert!(o.finish(first.id, Ok(paged(&first))));
        let _ = o.set_query("y", false, 1.0);
        let _ = o.cancel();
        let request = started(o.load_more());
        assert_eq!((request.query.as_str(), request.page), ("y", 0));
    }

    #[test]
    fn load_more_waits_for_a_running_load_and_a_last_page() {
        let mut o = options(0, 0);
        let _ = o.set_query("x", false, 0.0);
        assert_eq!(o.load_more(), Outcome::NOTHING, "while the pause runs");
        let first = started(o.tick(0.0));
        assert_eq!(
            o.load_more(),
            Outcome::NOTHING,
            "while the first page loads"
        );
        assert!(o.finish(first.id, Ok(page(&["x-0"], false))));
        assert_eq!(o.load_more(), Outcome::NOTHING, "after the last page");
    }

    #[test]
    fn reload_retries_a_failed_load_now_and_keeps_the_items_meanwhile() {
        let mut o = options(200, 0);
        let _ = o.set_query("a", false, 0.0);
        let first = started(o.tick(0.2));
        assert!(o.finish(first.id, Ok(page(&["Apple"], true))));
        let _ = o.set_query("b", false, 1.0);
        let failing = started(o.tick(1.2));
        assert!(o.finish(failing.id, Err("offline")));
        let retry = started(o.reload());
        assert_eq!((retry.query.as_str(), retry.page), ("b", 0));
        assert_eq!(o.status(), Status::Loading);
        assert_eq!(o.error(), None);
        assert_eq!(o.items(), ["Apple"]);
        assert!(o.finish(retry.id, Ok(page(&["Banana"], false))));
        assert_eq!(o.items(), ["Banana"]);
    }

    #[test]
    fn reload_replaces_a_load_that_waits_or_runs() {
        let mut o = options(200, 0);
        let _ = o.set_query("a", false, 0.0);
        let now = started(o.reload());
        assert_eq!(o.next_wake(), None, "the pause is over");
        let out = o.reload();
        assert_eq!(out.abort, Some(now.id));
        let latest = started(out);
        assert!(!o.finish(now.id, Ok(page(&["Old"], false))));
        assert!(o.finish(latest.id, Ok(page(&["Apple"], false))));
    }

    #[test]
    fn cancel_stops_the_pause_and_leaves_a_failure_failed() {
        let mut o = options(200, 0);
        let _ = o.set_query("a", false, 0.0);
        let out = o.cancel();
        assert_eq!((out.abort, out.changed), (None, true));
        assert_eq!(o.status(), Status::Idle);
        assert_eq!(o.tick(1.0).start, None);
        let failing = started(o.reload());
        assert!(o.finish(failing.id, Err("offline")));
        assert_eq!(o.cancel(), Outcome::NOTHING);
        assert_eq!(o.status(), Status::Error);
    }

    #[test]
    fn text_shorter_than_min_length_loads_nothing_and_clears_the_items() {
        let mut o = options(20, 3);
        let mut asked = Vec::new();
        let _ = o.set_query("pa", false, 0.0);
        assert_eq!(o.status(), Status::Idle);
        assert!(o.items().is_empty());
        let _ = o.set_query("par", false, 0.0);
        assert_eq!(o.status(), Status::Loading);
        let request = started(o.tick(0.02));
        asked.push(request.query.clone());
        assert!(o.finish(request.id, Ok(page(&["par-result"], false))));
        assert_eq!(o.items(), ["par-result"]);
        let _ = o.set_query("pa ", false, 0.1);
        assert_eq!(o.tick(0.2), Outcome::NOTHING);
        assert_eq!(asked, ["par"]);
        assert_eq!(o.query(), "pa ");
        assert!(o.items().is_empty());
        assert_eq!(o.status(), Status::Idle);
    }

    #[test]
    fn going_below_min_length_stops_a_load_in_flight() {
        let mut o = options(0, 2);
        let _ = o.set_query("pa", false, 0.0);
        let running = started(o.tick(0.01));
        let out = o.set_query("p", false, 0.02);
        assert_eq!(out.abort, Some(running.id));
        assert_eq!(o.status(), Status::Idle);
    }

    #[test]
    fn a_first_load_or_a_reload_for_short_text_loads_nothing() {
        let mut o = options(200, 1);
        assert_eq!(o.reload().start, None);
        assert_eq!(o.reload().start, None);
        assert_eq!(o.status(), Status::Idle);
    }

    #[test]
    fn min_length_counts_the_trimmed_texts_chars() {
        let mut o = options(0, 2);
        let _ = o.set_query(" é ", false, 0.0);
        assert_eq!(o.status(), Status::Idle, "one char, spaces trimmed");
        let _ = o.set_query("éé", false, 0.0);
        assert_eq!(o.status(), Status::Loading, "two chars, four bytes");
    }

    #[test]
    fn min_length_trims_the_spaces_javascripts_trim_removes() {
        let mut o = options(0, 1);
        for space in ['\u{FEFF}', ' ', '\t', '\u{A0}', '\u{2028}', '\u{3000}'] {
            let _ = o.set_query(&space.to_string(), false, 0.0);
            assert_eq!(o.status(), Status::Idle, "{space:?} is trimmed");
        }
        let _ = o.set_query("\u{85}", false, 0.0);
        assert_eq!(o.status(), Status::Loading, "U+0085 is kept");
    }

    #[test]
    fn javascript_trim_trims_the_spaces_javascripts_trim_removes() {
        assert_eq!(
            javascript_trim("\u{FEFF} \t\u{A0}a b\u{2028}\u{3000}"),
            "a b"
        );
        assert_eq!(javascript_trim("\u{FEFF}"), "");
        assert_eq!(javascript_trim("\u{85}"), "\u{85}");
    }

    #[test]
    fn short_text_again_changes_nothing() {
        let mut o = options(0, 2);
        let _ = o.set_query("ap", false, 0.0);
        let first = started(o.tick(0.0));
        assert!(o.finish(first.id, Ok(page(&["Apple"], true))));
        assert!(o.set_query("a", false, 0.0).changed, "clears the items");
        assert!(!o.set_query("a", false, 0.1).changed);
        assert!(o.set_query("b", false, 0.2).changed, "new text");
    }

    #[test]
    fn starting_the_load_that_waited_changes_nothing_a_view_reads() {
        let mut o = options(200, 0);
        assert!(o.set_query("a", false, 0.0).changed);
        let out = o.tick(0.2);
        assert!(out.start.is_some());
        assert!(!out.changed, "it read loading while it waited");
        assert!(!o.reload().changed, "a reload while it runs");
    }

    #[test]
    fn the_items_are_a_lists_rows() {
        struct Fruit(&'static str);
        impl Item for Fruit {
            type Key = &'static str;
            fn key(&self) -> &'static str {
                self.0
            }
            fn label(&self) -> &str {
                self.0
            }
        }
        let mut o: AsyncOptions<Fruit, ()> = AsyncOptions::new("", Config::default());
        let request = started(o.reload());
        let items = vec![Fruit("Apple"), Fruit("Banana")];
        assert!(o.finish(
            request.id,
            Ok(Page {
                items,
                has_more: false
            })
        ));
        assert_eq!(Collection::len(&o), 2);
        assert_eq!(o.label(1), "Banana");
        assert_eq!(o.index_of(&"Banana"), Some(1));
    }
}
