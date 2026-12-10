//! A command list: a search field over an always-open list of commands, as in a code editor's
//! command palette, ported from vercel's `command` at `35162ea`. Typing filters and ranks the
//! commands, the arrows move a highlight while focus stays in the field, Enter runs the
//! highlighted command, and a command can open a page of more commands.
//!
//! The app's rows are every page's commands in one [`Commands`] collection. A row names the
//! page it is on ([`Commands::page`]), and a command that opens a page names it by its own key
//! ([`Commands::opens_page`]), as vercel's data commands with `items` do. A page lists its rows
//! while the command that opens each page on the stack sits on the page below it, as vercel's
//! data pages are their opener's commands at each level, so a page opened again from inside
//! itself lists nothing. The machine keeps the search text, the stack of open pages with the
//! text typed on the page below each, the highlighted command, and which commands run.
//!
//! # Search and highlight
//!
//! The text filters the current page's rows by [`Filter`], [`Filter::Fuzzy`] by default as in
//! vercel, with the combobox's rules for group headers, separators and ranking. A command
//! matches by its label or by one of its keywords ([`Commands::keywords`]). Under
//! [`Filter::Fuzzy`] a keyword scores 0.95 of what the label would, as vercel's `fuzzyFilter`
//! scores it, so a label match wins a tie. Only the label is marked
//! ([`Presentation::matched`]).
//!
//! The highlight is a key, vercel's `value`. With [`Config::auto_highlight`], the first listed
//! command is highlighted while nothing else is, and new text or a new page highlights its best
//! match, the first command listed. Without it, nothing is highlighted until a key or the pointer
//! moves the highlight. Under [`Filter::Off`] the app lists the rows for new text or a new page,
//! so their best match is the first command the rows list at the next [`Input::Synchronize`],
//! which says the move. After the app's [`Action::Highlight`]`(None)` nothing is highlighted
//! until a key, the pointer, new text or a new page moves the highlight, so Enter runs nothing.
//! Rows that change keep the highlighted command while it is listed and enabled. When it
//! leaves, the highlight goes to the first command, or to none without auto highlight. The
//! highlighted command is also the selected option, as the APG's list autocomplete marks it
//! ([`Presentation::selected`]). Each move says why ([`Reason`]). The highlight the machine
//! picks with nothing highlighted before is a default, not a change, and says nothing.
//!
//! # Keys in the field
//!
//! Down and Up move to the next and previous enabled command and wrap with [`Config::wrap`].
//! Primary with Down or Up goes to the last or first command. Alt with Up is left to the host.
//! PageDown and PageUp move a page and stop at the ends. Home, End, Left and Right stay the
//! field's, for its caret, right to left too. Enter runs the highlighted command, and with none
//! is taken so it submits nothing. Escape clears the text, else goes back a page, else is left
//! to a dialog around the list. Backspace in the empty field goes back a page.
//!
//! # Running a command
//!
//! Enter, a press, a shortcut ([`Input::Shortcut`]) and the app's [`Action::Run`] run a
//! command. A disabled command and one whose action still runs ([`Command::is_pending`]) run
//! nothing. A command that opens a page opens it: its key goes on the stack, the text typed on
//! this page is kept with it, and the field empties. Going back puts that text back. Any other
//! command is handed to the app ([`Outcome::run`]). The app says when its action runs on
//! ([`Action::Started`]) and when it ends ([`Action::Finished`]). Each command is pending on its
//! own. One that failed is [`Command::failed`] until it runs again.
//!
//! # Announcements
//!
//! Half a second after the text changes, the count of listed commands is announced
//! ([`Announcement::ResultCount`], [`Announcement::NoResults`]), unless the text is empty or
//! only spaces ([`javascript_trim`]), as vercel's `announceResults` says it after typing
//! pauses. A second after a command starts to run, while some command still runs,
//! [`Announcement::Pending`] is announced once, as vercel's `pendingAnnouncement`. The host
//! sends [`Input::Synchronize`] from its poll for both, and asks for a frame at
//! [`Command::next_wake`].
//!
//! # Cost
//!
//! Listing the current page reads every row once, O(rows), plus the filter's score of each
//! command on the page and of its keywords, O(text × label) characters each, plus
//! [`Collection::index_of`] for each open page. [`Command::presentation`] and every input list
//! the page once. An input that runs a command also finds it with [`Collection::index_of`] and
//! looks through the pending commands, O(pending), and lists the page again when the command
//! opens one.
//!
//! # Differences from vercel's command at `35162ea`
//!
//! - A page is named by the key of the command that opens it. Vercel's composed `page` prop
//!   names any `CommandPage`, so two commands can open one page. A page whose opener isn't on
//!   the page below lists nothing and highlights nothing. Vercel takes a page missing from its
//!   data for a composed one whose commands have yet to mount, and keeps the highlight it had,
//!   which Enter then runs unseen.
//! - [`Action::Highlight`] takes only a listed, enabled command, so the highlight is always a
//!   command Enter runs. Vercel's `setValue` takes any key: a disabled command, which Enter
//!   then skips, or one not listed, which Enter runs unseen.
//! - [`Action::Highlight`]`(None)` lasts until a key, the pointer, new text or a new page moves
//!   the highlight. Vercel's also ends when its items change, which picks the best match again.
//!   The machine never holds the rows, so it can't tell when they change.
//! - A command that opens a page keeps the text at the depth of the page it opens from, after
//!   the app's [`Action::SetPages`] adds pages too. Vercel's `queries` has no entry for a page
//!   its `setPages` added, so its next push keeps the text a page too low: after `setPages`
//!   goes from one page to two while the field holds `palette`, and a command opens a third
//!   page, going back three times puts back empty text, `palette` and the first page's text.
//!   Here it puts back `palette`, empty text and the first page's text.
//! - Accents count when the text filters, as [`fuzzy`](crate::fuzzy) says, so "CALÉ" finds no
//!   "Calendar". Vercel folds them.
//! - Vercel's `emptyItems`, the suggestions shown on the first page while the text is empty,
//!   and its async results (`status`, `onLoadMore`) aren't ported.
//! - An item's `onSelect`, which runs before `onAction` and can cancel it, isn't ported: the
//!   app's one action decides.
//! - Vercel's `onValueChange` hands over the command's index among the listed commands for a
//!   virtualized list to scroll to. Here the outcome asks the host to reveal the command
//!   ([`Effect::Reveal`]).
//! - Vercel's primary with Down reads the Meta key, which is the Windows key off Apple
//!   platforms. Here it is [`Mods::primary`](crate::Mods::primary), Ctrl there.
//! - Vercel's Control with N and P move the highlight on Apple platforms. Here they are left to
//!   the field.
//! - The count is said for text the app sets too. Vercel says it for any text change, the
//!   same.
//! - What needs a browser or a server isn't ported: a command rendered as a link, the
//!   server-rendered groups of vercel's `command-group-server-hidden` change, and a touch
//!   screen reader's focus in the list.
//! - Vercel's agent `run` action (`command-agent-run`, `agent-run-one-command`) runs a command
//!   for an AI agent that reads the page's marks. A desktop host has no such agent, so it isn't
//!   ported. The app's [`Action::Run`] runs a command by its key.

use std::borrow::Cow;
use std::fmt::Debug;
use std::hash::Hash;
use std::num::NonZeroUsize;

use crate::async_options::javascript_trim;
use crate::combobox::{self, Projected, listing};
pub use crate::combobox::{Filter, Presentation};
use crate::listbox::Edge;
use crate::nav::{Disabled, PageWithNoRow, Policy};
use crate::{
    Announcement, Collection, Direction, Effect, Item, KeyName, KeyPress, ListTarget, Navigation,
};

/// Seconds after the text changes until the count is said, vercel's `ANNOUNCE_DELAY`.
pub const COUNT_DELAY: f64 = 0.5;
/// Seconds a command runs until [`Announcement::Pending`] is said, vercel's
/// `PENDING_ANNOUNCE_DELAY`.
pub const PENDING_DELAY: f64 = 1.0;
pub(crate) const KEYWORD_WEIGHT: f64 = 0.95;

/// The app's commands, every page's in one [`Collection`] in display order. Group headers and
/// separators sit on a page as commands do.
pub trait Commands: Collection {
    /// The page row `index` is on: `None` for the first page, else the key of the command that
    /// opens it. Default: the first page.
    fn page(&self, index: usize) -> Option<Self::Key> {
        let _ = index;
        None
    }

    /// Whether running command `index` opens its page, the rows whose [`Commands::page`] is its
    /// key, instead of handing it to the app. Default: no.
    fn opens_page(&self, index: usize) -> bool {
        let _ = index;
        false
    }

    /// Words the search matches besides the label, vercel's `keywords`. Default: none.
    fn keywords(&self, index: usize) -> Vec<Cow<'_, str>> {
        let _ = index;
        Vec::new()
    }

    /// The keys that run command `index` wherever the list is, as vercel writes them: `"mod+p"`.
    /// The machine never reads them; the host binds them and sends [`Input::Shortcut`].
    /// Default: none.
    fn shortcut(&self, index: usize) -> Option<Cow<'_, str>> {
        let _ = index;
        None
    }
}

/// One row of a plain `Vec<T>` or `[T]` of commands, which then is a [`Commands`] collection.
pub trait CommandItem: Item {
    /// The page the row is on, as [`Commands::page`] says.
    fn page(&self) -> Option<Self::Key> {
        None
    }

    /// Whether running the command opens its page, as [`Commands::opens_page`] says.
    fn opens_page(&self) -> bool {
        false
    }

    /// Words the search matches besides the label, as [`Commands::keywords`] says.
    fn keywords(&self) -> Vec<Cow<'_, str>> {
        Vec::new()
    }

    /// The keys that run the command, as [`Commands::shortcut`] says.
    fn shortcut(&self) -> Option<&str> {
        None
    }
}

impl<T: CommandItem> Commands for [T] {
    fn page(&self, index: usize) -> Option<T::Key> {
        self[index].page()
    }

    fn opens_page(&self, index: usize) -> bool {
        self[index].opens_page()
    }

    fn keywords(&self, index: usize) -> Vec<Cow<'_, str>> {
        self[index].keywords()
    }

    fn shortcut(&self, index: usize) -> Option<Cow<'_, str>> {
        self[index].shortcut().map(Cow::Borrowed)
    }
}

impl<T: CommandItem> Commands for Vec<T> {
    fn page(&self, index: usize) -> Option<T::Key> {
        self.as_slice().page(index)
    }

    fn opens_page(&self, index: usize) -> bool {
        self.as_slice().opens_page(index)
    }

    fn keywords(&self, index: usize) -> Vec<Cow<'_, str>> {
        self.as_slice().keywords(index)
    }

    fn shortcut(&self, index: usize) -> Option<Cow<'_, str>> {
        self.as_slice().shortcut(index)
    }
}

/// How a command list searches and moves. The default is vercel's: a fuzzy filter, the best
/// match highlighted, and arrows that wrap.
#[derive(Clone, Copy, Debug)]
pub struct Config {
    /// How the text narrows the commands.
    pub filter: Filter,
    /// The first listed command is highlighted while nothing else is, and the best match as the
    /// text changes, so Enter runs it.
    pub auto_highlight: bool,
    /// Down on the last command goes to the first, and Up on the first to the last.
    pub wrap: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            filter: Filter::Fuzzy,
            auto_highlight: true,
            wrap: true,
        }
    }
}

/// Why the highlight, the text or the pages changed, vercel's change reasons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Reason {
    /// An arrow or a page key moved the highlight: `list-navigation`.
    Navigation,
    /// The pointer moved onto a command: `item-hover`.
    Hover,
    /// The user changed the field's text: `input-change`.
    Typing,
    /// Enter, a press or the app ran a command that opened a page: `item-press`.
    Press,
    /// A command's shortcut ran a command that opened a page.
    Shortcut,
    /// Backspace in the empty field went back a page.
    Back,
    /// Escape cleared the text or went back a page: `escape-key`.
    Escape,
    /// The highlighted command left the list: `item-removed`.
    Removed,
    /// The app asked for it ([`Action`]): `imperative`.
    App,
}

/// A request from the app, vercel's controller.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Action<K> {
    /// Highlights this listed, enabled command, or nothing until a key, the pointer, new text or
    /// a new page moves the highlight. Any other key is refused.
    Highlight(Option<K>),
    /// Sets the text, which filters the commands.
    SetQuery(String),
    /// Opens the page of the command with this key on top of the current one. The field empties.
    Push(K),
    /// Goes back a page and puts back the text typed there.
    Pop,
    /// Replaces the stack of pages, from the first opened to the current one. The text stays,
    /// and so does the text kept for each depth of the stack, which going back from that depth
    /// puts back, as vercel's `queries`. Going back to a depth with no text kept empties the
    /// field. The same stack changes nothing.
    SetPages(Vec<K>),
    /// Runs this command, or the highlighted one, as Enter would.
    Run(Option<K>),
    /// The app's action for this command, handed over in [`Outcome::run`], runs on: the command
    /// is pending until [`Action::Finished`].
    Started(K),
    /// The app's action for this command ended, and `failed` says whether it failed.
    Finished {
        /// The command.
        key: K,
        /// The action failed: the command is [`Command::failed`] until it runs again.
        failed: bool,
    },
}

/// An input to [`Command::apply`].
#[non_exhaustive]
pub enum Input<'a, K> {
    /// A key pressed in the field.
    Key {
        /// The key and its modifiers.
        press: KeyPress<'a>,
        /// An input method is composing: every key is its own.
        composing: bool,
        /// The rows PageUp and PageDown move, vercel's 10.
        page: NonZeroUsize,
    },
    /// The field's whole text after the user changed it.
    Edited(String),
    /// The pointer moved onto the command with this key.
    Hover(K),
    /// A press on the command with this key.
    Press(K),
    /// The keys of this command's shortcut were pressed, whatever page or text hides it.
    Shortcut(K),
    /// A request from the app.
    Action(Action<K>),
    /// Brings the highlight level with rows that changed, and says what is due. The host sends
    /// it from its poll.
    Synchronize,
}

/// What one input did. Write the field, carry out the effects, run the command, then tell the
/// app of the changes.
#[must_use = "write the field, carry out the effects, run the command, then notify the app"]
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome<K> {
    /// The input was the command list's: consume it.
    pub handled: bool,
    /// State the view reads changed.
    pub changed: bool,
    /// Why the highlighted command changed, when it did ([`Command::highlighted`]). `None` for a
    /// default the machine picked with nothing highlighted before.
    pub highlight: Option<Reason>,
    /// Why the text changed, when it did ([`Command::query`]).
    pub query: Option<Reason>,
    /// Why the stack of pages changed, when it did ([`Command::pages`]).
    pub pages: Option<Reason>,
    /// Text to put in the field, when anything but typing changed it.
    pub editor: Option<String>,
    /// A command for the app to run: its action.
    pub run: Option<K>,
    /// A command to scroll into view, and what to announce.
    pub effects: Vec<Effect<ListTarget<K>>>,
}

impl<K> Outcome<K> {
    fn new(handled: bool) -> Self {
        Outcome {
            handled,
            changed: false,
            highlight: None,
            query: None,
            pages: None,
            editor: None,
            run: None,
            effects: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Busy {
    Idle,
    Since(f64),
    Said,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Follow {
    Kept,
    Cleared,
    BestMatch(Reason),
}

/// A command list's behavior state. It stores keys and text, never rows: every method takes the
/// rows as they are now.
#[derive(Clone, Debug)]
pub struct Command<K> {
    query: String,
    pages: Vec<K>,
    queries: Vec<String>,
    highlight: Option<K>,
    follow: Follow,
    pending: Vec<K>,
    busy: Busy,
    failed: Option<K>,
    count_due: Option<f64>,
    config: Config,
}

impl<K: Clone + Eq + Hash + Debug> Command<K> {
    /// A command list on its first page with no text, its first command highlighted under
    /// [`Config::auto_highlight`].
    pub fn new<C: Commands<Key = K> + ?Sized>(rows: &C, config: Config) -> Self {
        let mut command = Command {
            query: String::new(),
            pages: Vec::new(),
            queries: Vec::new(),
            highlight: None,
            follow: Follow::Kept,
            pending: Vec::new(),
            busy: Busy::Idle,
            failed: None,
            count_due: None,
            config,
        };
        let view = command.listed(rows);
        command.highlight = command
            .best_match(&view)
            .map(|index| view.key(index).clone());
        command
    }

    /// The search text.
    pub fn query(&self) -> &str {
        &self.query
    }

    /// The stack of open pages, from the first opened to the current one. Empty on the first
    /// page.
    pub fn pages(&self) -> impl Iterator<Item = &K> {
        self.pages.iter()
    }

    /// The current page, `None` on the first page.
    pub fn page(&self) -> Option<&K> {
        self.pages.last()
    }

    /// The highlighted command, as the last input settled it.
    pub fn highlighted(&self) -> Option<&K> {
        self.highlight.as_ref()
    }

    /// Whether the app's action for this command still runs.
    pub fn is_pending(&self, key: &K) -> bool {
        self.pending.contains(key)
    }

    /// The command whose action failed last, until it runs again.
    pub fn failed(&self) -> Option<&K> {
        self.failed.as_ref()
    }

    /// How the list searches and moves.
    pub fn config(&self) -> Config {
        self.config
    }

    /// When the next announcement is due, on the clock of the inputs: the count after the text
    /// changed, or [`Announcement::Pending`]. The host asks for a frame then.
    pub fn next_wake(&self) -> Option<f64> {
        let busy = match self.busy {
            Busy::Since(since) => Some(since + PENDING_DELAY),
            Busy::Idle | Busy::Said => None,
        };
        match (self.count_due, busy) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// The current page's rows listed for the text, the highlight resolved against them: the
    /// highlighted command while it is listed and enabled, else the first listed command under
    /// [`Config::auto_highlight`], or none after the app cleared the highlight. The highlighted
    /// command reads selected too. Always open.
    pub fn presentation<C: Commands<Key = K> + ?Sized>(&self, rows: &C) -> Presentation<K> {
        let mut view = self.listed(rows);
        let shown = self.shown(&view);
        view.open_highlighting_and_selecting(shown);
        view
    }

    /// One input, at `now` seconds on the host's clock.
    pub fn apply<C: Commands<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        now: f64,
        input: Input<'_, K>,
    ) -> Outcome<K> {
        match input {
            Input::Key {
                composing: true, ..
            } => Outcome::new(false),
            Input::Key { press, page, .. } => self.key(rows, now, &press, page),
            Input::Edited(text) if text == self.query => Outcome::new(false),
            Input::Edited(text) => self.search(rows, now, text, Reason::Typing),
            Input::Hover(key) => self.hover(rows, key),
            Input::Press(key) => self.run(rows, now, key, Reason::Press),
            Input::Shortcut(key) => self.run(rows, now, key, Reason::Shortcut),
            Input::Action(action) => self.act(rows, now, action),
            Input::Synchronize => self.synchronize(rows, now),
        }
    }

    fn act<C: Commands<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        now: f64,
        action: Action<K>,
    ) -> Outcome<K> {
        match action {
            Action::Highlight(None) => {
                let out = self.move_to(None, Reason::App);
                let was = std::mem::replace(&mut self.follow, Follow::Cleared);
                Outcome {
                    changed: out.changed || was != Follow::Cleared,
                    ..out
                }
            }
            Action::Highlight(Some(key)) => match enabled(&self.presentation(rows), &key) {
                Some(_) => self.move_to(Some(key), Reason::App),
                None => Outcome::new(false),
            },
            Action::SetQuery(text) if text == self.query => Outcome::new(true),
            Action::SetQuery(text) => self.search(rows, now, text, Reason::App),
            Action::Push(page) => self.push(rows, now, page, Reason::App),
            Action::Pop => self.pop(rows, now, Reason::App),
            Action::SetPages(pages) if pages == self.pages => Outcome::new(true),
            Action::SetPages(pages) => {
                self.pages = pages;
                let mut out = Outcome::new(true);
                out.changed = true;
                out.pages = Some(Reason::App);
                self.highlight_best_match(rows, out, Reason::App)
            }
            Action::Run(Some(key)) => self.run(rows, now, key, Reason::Press),
            Action::Run(None) => self.enter(rows, now),
            Action::Started(key) => {
                let mut out = Outcome::new(true);
                if !self.pending.contains(&key) {
                    self.pending.push(key);
                    out.changed = true;
                }
                if self.busy == Busy::Idle {
                    self.busy = Busy::Since(now);
                }
                out
            }
            Action::Finished { key, failed } => {
                let before = self.pending.len();
                self.pending.retain(|pending| *pending != key);
                if self.pending.is_empty() {
                    self.busy = Busy::Idle;
                }
                let mut out = Outcome::new(true);
                out.changed = self.pending.len() != before;
                if failed {
                    out.changed |= self.failed.as_ref() != Some(&key);
                    self.failed = Some(key);
                }
                out
            }
        }
    }

    fn key<C: Commands<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        now: f64,
        press: &KeyPress<'_>,
        page: NonZeroUsize,
    ) -> Outcome<K> {
        let mods = press.mods;
        let page = |direction| Navigation::Page {
            direction,
            stride: page,
        };
        let to = match press.key {
            KeyName::Down if mods.primary => Navigation::Last,
            KeyName::Up if mods.primary => Navigation::First,
            KeyName::Up if mods.alt => return Outcome::new(false),
            KeyName::Down => Navigation::Next,
            KeyName::Up => Navigation::Previous,
            KeyName::PageDown => page(Direction::Forward),
            KeyName::PageUp => page(Direction::Backward),
            KeyName::Enter => return self.enter(rows, now),
            KeyName::Escape if !self.query.is_empty() => {
                return self.search(rows, now, String::new(), Reason::Escape);
            }
            KeyName::Escape => return self.pop(rows, now, Reason::Escape),
            KeyName::Backspace if self.query.is_empty() => {
                return self.pop(rows, now, Reason::Back);
            }
            _ => return Outcome::new(false),
        };
        self.step(rows, &to)
    }

    fn enter<C: Commands<Key = K> + ?Sized>(&mut self, rows: &C, now: f64) -> Outcome<K> {
        let view = self.presentation(rows);
        match view.highlighted() {
            Some(index) => self.run(rows, now, view.key(index).clone(), Reason::Press),
            None => Outcome::new(true),
        }
    }

    fn step<C: Commands<Key = K> + ?Sized>(&mut self, rows: &C, to: &Navigation<K>) -> Outcome<K> {
        let view = self.presentation(rows);
        let edge = match self.config.wrap {
            true => Edge::Wrap,
            false => Edge::Clamp,
        };
        let policy = Policy {
            disabled: Disabled::Skip,
            edge,
            page_with_no_row: PageWithNoRow::ByDirection,
        };
        let listed = Projected { rows, view: &view };
        match policy.land(&listed, view.highlighted(), to) {
            Some(index) => self.move_to(Some(view.key(index).clone()), Reason::Navigation),
            None => Outcome::new(true),
        }
    }

    fn hover<C: Commands<Key = K> + ?Sized>(&mut self, rows: &C, key: K) -> Outcome<K> {
        let view = self.presentation(rows);
        if enabled(&view, &key).is_none() {
            return Outcome::new(false);
        }
        let mut out = self.move_to(Some(key), Reason::Hover);
        out.effects.clear();
        out
    }

    fn move_to(&mut self, key: Option<K>, reason: Reason) -> Outcome<K> {
        let mut out = Outcome::new(true);
        self.follow = Follow::Kept;
        if key == self.highlight {
            return out;
        }
        self.highlight = key.clone();
        out.changed = true;
        out.highlight = Some(reason);
        out.effects.extend(key.map(|key| Effect::Reveal {
            target: ListTarget::Item(key),
        }));
        out
    }

    fn run<C: Commands<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        now: f64,
        key: K,
        reason: Reason,
    ) -> Outcome<K> {
        let Some(index) = rows
            .index_of(&key)
            .filter(|&index| rows.row_kind(index) == crate::RowKind::Choice)
        else {
            return Outcome::new(false);
        };
        let mut out = Outcome::new(true);
        if rows.disabled(index) || self.pending.contains(&key) {
            return out;
        }
        if self.failed.as_ref() == Some(&key) {
            self.failed = None;
            out.changed = true;
        }
        if rows.opens_page(index) {
            let pushed = self.push(rows, now, key, reason);
            return Outcome {
                changed: true,
                ..pushed
            };
        }
        out.run = Some(key);
        out
    }

    fn push<C: Commands<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        now: f64,
        page: K,
        reason: Reason,
    ) -> Outcome<K> {
        let query = std::mem::take(&mut self.query);
        let mut out = Outcome::new(true);
        out.changed = true;
        out.pages = Some(reason);
        if !query.is_empty() {
            out.query = Some(reason);
            out.editor = Some(String::new());
        }
        self.queries.resize(self.pages.len(), String::new());
        self.queries.push(query);
        self.pages.push(page);
        self.count_due = self.count_after(now);
        self.highlight_best_match(rows, out, reason)
    }

    fn pop<C: Commands<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        now: f64,
        reason: Reason,
    ) -> Outcome<K> {
        if self.pages.pop().is_none() {
            return Outcome::new(false);
        }
        let depth = self.pages.len();
        let query = self.queries.get(depth).cloned().unwrap_or_default();
        self.queries.truncate(depth);
        let mut out = Outcome::new(true);
        out.changed = true;
        out.pages = Some(reason);
        if query != self.query {
            out.query = Some(reason);
            out.editor = Some(query.clone());
        }
        self.query = query;
        self.count_due = self.count_after(now);
        self.highlight_best_match(rows, out, reason)
    }

    fn search<C: Commands<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        now: f64,
        text: String,
        reason: Reason,
    ) -> Outcome<K> {
        let mut out = Outcome::new(true);
        out.changed = true;
        out.query = Some(reason);
        if reason != Reason::Typing {
            out.editor = Some(text.clone());
        }
        self.query = text;
        self.count_due = self.count_after(now);
        self.highlight_best_match(rows, out, reason)
    }

    fn count_after(&self, now: f64) -> Option<f64> {
        let blank = javascript_trim(&self.query).is_empty();
        (!blank).then_some(now + COUNT_DELAY)
    }

    fn highlight_best_match<C: Commands<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        out: Outcome<K>,
        reason: Reason,
    ) -> Outcome<K> {
        if self.config.auto_highlight && matches!(self.config.filter, Filter::Off) {
            self.follow = Follow::BestMatch(reason);
            return out;
        }
        let view = self.listed(rows);
        let target = match self.config.auto_highlight {
            true => self.best_match(&view),
            false => self.kept(&view),
        };
        let moved = self.move_to(target.map(|index| view.key(index).clone()), reason);
        merge(out, moved)
    }

    fn synchronize<C: Commands<Key = K> + ?Sized>(&mut self, rows: &C, now: f64) -> Outcome<K> {
        let view = self.listed(rows);
        let target = self.shown(&view).map(|index| view.key(index).clone());
        let mut out = match self.follow {
            Follow::Cleared => Outcome::new(false),
            Follow::BestMatch(reason) => self.move_to(target, reason),
            Follow::Kept if self.highlight.is_none() => Outcome {
                highlight: None,
                ..self.move_to(target, Reason::Removed)
            },
            Follow::Kept => self.move_to(target, Reason::Removed),
        };
        out.handled = false;
        if self.count_due.is_some_and(|due| due <= now) {
            self.count_due = None;
            out.effects
                .push(Effect::Announce(match NonZeroUsize::new(view.options()) {
                    Some(count) => Announcement::ResultCount(count),
                    None => Announcement::NoResults,
                }));
        }
        if let Busy::Since(since) = self.busy
            && since + PENDING_DELAY <= now
        {
            self.busy = Busy::Said;
            out.effects.push(Effect::Announce(Announcement::Pending));
        }
        out
    }

    fn shown(&self, view: &Presentation<K>) -> Option<usize> {
        match self.follow {
            Follow::Kept => self.kept(view).or_else(|| self.best_match(view)),
            Follow::Cleared => None,
            Follow::BestMatch(_) => self.best_match(view),
        }
    }

    fn best_match(&self, view: &Presentation<K>) -> Option<usize> {
        let first = (0..view.len()).find(|&index| view.takes(index));
        first.filter(|_| self.config.auto_highlight)
    }

    fn kept(&self, view: &Presentation<K>) -> Option<usize> {
        self.highlight.as_ref().and_then(|key| enabled(view, key))
    }

    fn listed<C: Commands<Key = K> + ?Sized>(&self, rows: &C) -> Presentation<K> {
        let (filter, query) = (self.config.filter, self.query.as_str());
        let page = self.page();
        let read = match self.each_page_opens_from_the_one_below(rows) {
            true => 0..rows.len(),
            false => 0..0,
        };
        let on_page = read.filter(|&index| rows.page(index).as_ref() == page);
        let folded = combobox::fold(query.trim());
        let weight = match filter {
            Filter::Fuzzy => KEYWORD_WEIGHT,
            _ => 1.0,
        };
        let score = |index| {
            let label = filter.score(&rows.label(index), query, &folded);
            let keywords = rows.keywords(index).into_iter();
            let words = keywords.filter_map(|word| filter.score(&word, query, &folded));
            let words = words.map(|score| score * weight);
            label.into_iter().chain(words).reduce(f64::max)
        };
        listing(rows, on_page, filter, query, score)
    }

    fn each_page_opens_from_the_one_below<C: Commands<Key = K> + ?Sized>(&self, rows: &C) -> bool {
        let mut below = None;
        self.pages.iter().all(|page| {
            let opener = rows.index_of(page);
            let opens_here = opener.is_some_and(|index| rows.page(index).as_ref() == below);
            below = Some(page);
            opens_here
        })
    }
}

fn enabled<K: Clone + Eq + Hash + Debug>(view: &Presentation<K>, key: &K) -> Option<usize> {
    view.index_of(key).filter(|&index| view.takes(index))
}

fn merge<K>(mut out: Outcome<K>, next: Outcome<K>) -> Outcome<K> {
    out.handled |= next.handled;
    out.changed |= next.changed;
    out.highlight = next.highlight.or(out.highlight);
    out.query = next.query.or(out.query);
    out.pages = next.pages.or(out.pages);
    out.editor = next.editor.or(out.editor);
    out.run = next.run.or(out.run);
    out.effects.extend(next.effects);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{KeyName, Mods, RowKind};

    #[derive(Clone, Copy)]
    struct Row {
        key: &'static str,
        label: &'static str,
        kind: RowKind,
        disabled: bool,
        page: Option<&'static str>,
        opens: bool,
        keywords: &'static [&'static str],
        shortcut: Option<&'static str>,
    }

    const COMMAND: Row = Row {
        key: "",
        label: "",
        kind: RowKind::Choice,
        disabled: false,
        page: None,
        opens: false,
        keywords: &[],
        shortcut: None,
    };

    impl Item for Row {
        type Key = &'static str;
        fn key(&self) -> &'static str {
            self.key
        }
        fn label(&self) -> &str {
            self.label
        }
        fn disabled(&self) -> bool {
            self.disabled
        }
        fn row_kind(&self) -> RowKind {
            self.kind
        }
    }

    impl CommandItem for Row {
        fn page(&self) -> Option<&'static str> {
            self.page
        }
        fn opens_page(&self) -> bool {
            self.opens
        }
        fn keywords(&self) -> Vec<Cow<'_, str>> {
            self.keywords
                .iter()
                .map(|word| Cow::Borrowed(*word))
                .collect()
        }
        fn shortcut(&self) -> Option<&str> {
            self.shortcut
        }
    }

    fn command(key: &'static str, label: &'static str) -> Row {
        Row {
            key,
            label,
            ..COMMAND
        }
    }

    fn header(key: &'static str, label: &'static str) -> Row {
        Row {
            kind: RowKind::GroupHeader,
            ..command(key, label)
        }
    }

    fn fixture() -> Vec<Row> {
        let theme = |key, label| Row {
            page: Some("theme"),
            ..command(key, label)
        };
        vec![
            header("suggestions", "Suggestions"),
            command("calendar", "Calendar"),
            Row {
                keywords: &["smiley"],
                ..command("emoji", "Search Emoji")
            },
            Row {
                disabled: true,
                ..command("calculator", "Calculator")
            },
            Row {
                kind: RowKind::Separator,
                ..command("separator", "")
            },
            header("settings-group", "Settings"),
            Row {
                shortcut: Some("mod+p"),
                ..command("profile", "Profile")
            },
            Row {
                shortcut: Some("mod+b"),
                ..command("billing", "Billing")
            },
            Row {
                opens: true,
                ..command("theme", "Change theme…")
            },
            Row {
                shortcut: Some("mod+s"),
                ..command("settings", "Settings")
            },
            theme("light", "Light"),
            theme("dark", "Dark"),
            theme("system", "System"),
        ]
    }

    fn fresh(rows: &[Row]) -> Command<&'static str> {
        Command::new(rows, Config::default())
    }

    fn press(key: KeyName<'static>, mods: Mods) -> Input<'static, &'static str> {
        Input::Key {
            press: KeyPress {
                key,
                mods,
                repeat: false,
                now: 0.0,
            },
            composing: false,
            page: NonZeroUsize::new(10).unwrap(),
        }
    }

    fn key(name: KeyName<'static>) -> Input<'static, &'static str> {
        press(name, Mods::NONE)
    }

    fn typed(text: &str) -> Input<'static, &'static str> {
        Input::Edited(text.to_owned())
    }

    fn listed(command: &Command<&'static str>, rows: &[Row]) -> Vec<&'static str> {
        let view = command.presentation(rows);
        (0..view.len())
            .filter(|&index| view.row_kind(index) == RowKind::Choice)
            .map(|index| *view.key(index))
            .collect()
    }

    #[test]
    fn the_first_command_is_highlighted_at_first_and_reads_selected() {
        let rows = fixture();
        let command = fresh(&rows);
        assert_eq!(command.highlighted(), Some(&"calendar"));
        let view = command.presentation(&rows);
        let calendar = view.index_of(&"calendar");
        assert_eq!((view.highlighted(), view.selected()), (calendar, calendar));
        assert!(view.is_open());
        assert_eq!(
            listed(&command, &rows),
            [
                "calendar",
                "emoji",
                "calculator",
                "profile",
                "billing",
                "theme",
                "settings"
            ]
        );
    }

    #[test]
    fn typing_ranks_the_commands_within_and_among_groups_and_highlights_the_best() {
        let rows = fixture();
        let mut command = fresh(&rows);
        let out = command.apply(&rows, 0.0, typed("se"));
        let view = command.presentation(&rows);
        let keys: Vec<_> = (0..view.len()).map(|index| *view.key(index)).collect();
        assert_eq!(keys, ["settings-group", "settings", "suggestions", "emoji"]);
        assert_eq!(command.highlighted(), Some(&"settings"));
        assert_eq!(out.highlight, Some(Reason::Typing));
        assert_eq!(out.query, Some(Reason::Typing));
        assert_eq!(out.editor, None, "the field already holds typed text");
    }

    #[test]
    fn keywords_match_as_labels_do_and_fuzzy_finds_letters_across_words() {
        let rows = fixture();
        let mut command = fresh(&rows);
        let _ = command.apply(&rows, 0.0, typed("smiley"));
        assert_eq!(listed(&command, &rows), ["emoji"]);
        let _ = command.apply(&rows, 0.0, typed("sem"));
        assert_eq!(listed(&command, &rows), ["emoji"]);
        let _ = command.apply(&rows, 0.0, typed("CALE"));
        assert_eq!(listed(&command, &rows), ["calendar"]);
        let _ = command.apply(&rows, 0.0, typed("zzzz"));
        assert_eq!(listed(&command, &rows), Vec::<&str>::new());
        assert_eq!(command.highlighted(), None);
    }

    #[test]
    fn a_label_match_beats_the_same_keyword_match() {
        let rows = vec![
            Row {
                keywords: &["deploy"],
                ..command("ship", "Ship it")
            },
            command("deploy", "Deploy"),
        ];
        let mut command = fresh(&rows);
        let _ = command.apply(&rows, 0.0, typed("deploy"));
        assert_eq!(listed(&command, &rows), ["deploy", "ship"]);
    }

    #[test]
    fn arrows_skip_disabled_commands_wrap_and_move_no_focus() {
        let rows = fixture();
        let mut command = fresh(&rows);
        let out = command.apply(&rows, 0.0, key(KeyName::Down));
        assert_eq!(command.highlighted(), Some(&"emoji"));
        assert_eq!(out.highlight, Some(Reason::Navigation));
        let reveal = Effect::Reveal {
            target: ListTarget::Item("emoji"),
        };
        assert_eq!(out.effects, [reveal]);
        let _ = command.apply(&rows, 0.0, key(KeyName::Down));
        assert_eq!(command.highlighted(), Some(&"profile"));
        for _ in 0..3 {
            let _ = command.apply(&rows, 0.0, key(KeyName::Up));
        }
        assert_eq!(command.highlighted(), Some(&"settings"));
    }

    #[test]
    fn without_wrap_the_arrows_stop_at_the_ends() {
        let rows = fixture();
        let config = Config {
            wrap: false,
            ..Config::default()
        };
        let mut command = Command::new(&*rows, config);
        let out = command.apply(&rows, 0.0, key(KeyName::Up));
        assert!(out.handled);
        assert_eq!(command.highlighted(), Some(&"calendar"));
    }

    #[test]
    fn primary_with_the_arrows_goes_to_the_ends_and_a_page_stops_there() {
        let rows = fixture();
        let mut command = fresh(&rows);
        let primary = Mods {
            primary: true,
            ..Mods::NONE
        };
        let _ = command.apply(&rows, 0.0, press(KeyName::Down, primary));
        assert_eq!(command.highlighted(), Some(&"settings"));
        let _ = command.apply(&rows, 0.0, press(KeyName::Up, primary));
        assert_eq!(command.highlighted(), Some(&"calendar"));
        let _ = command.apply(&rows, 0.0, key(KeyName::PageDown));
        assert_eq!(command.highlighted(), Some(&"settings"));
        let _ = command.apply(&rows, 0.0, key(KeyName::PageDown));
        assert_eq!(
            command.highlighted(),
            Some(&"settings"),
            "a page stops at the end"
        );
    }

    #[test]
    fn the_caret_keys_and_alt_up_stay_the_fields() {
        let rows = fixture();
        let mut command = fresh(&rows);
        let alt = Mods {
            alt: true,
            ..Mods::NONE
        };
        for input in [
            key(KeyName::Home),
            key(KeyName::End),
            key(KeyName::Left),
            key(KeyName::Right),
            press(KeyName::Up, alt),
        ] {
            let out = command.apply(&rows, 0.0, input);
            assert!(!out.handled);
            assert_eq!(command.highlighted(), Some(&"calendar"));
        }
    }

    #[test]
    fn enter_runs_the_highlighted_command_and_with_none_runs_nothing() {
        let rows = fixture();
        let mut command = fresh(&rows);
        let _ = command.apply(&rows, 0.0, key(KeyName::Down));
        let out = command.apply(&rows, 0.0, key(KeyName::Enter));
        assert_eq!((out.handled, out.run), (true, Some("emoji")));

        let config = Config {
            auto_highlight: false,
            ..Config::default()
        };
        let mut command = Command::new(&*rows, config);
        let out = command.apply(&rows, 0.0, key(KeyName::Enter));
        assert_eq!(
            (out.handled, out.run),
            (true, None),
            "Enter submits nothing"
        );
    }

    #[test]
    fn without_auto_highlight_nothing_is_highlighted_until_the_keys_move() {
        let rows = fixture();
        let config = Config {
            auto_highlight: false,
            ..Config::default()
        };
        let mut command = Command::new(&*rows, config);
        assert_eq!(command.highlighted(), None);
        let _ = command.apply(&rows, 0.0, typed("cal"));
        assert_eq!(command.highlighted(), None);
        let _ = command.apply(&rows, 0.0, key(KeyName::Down));
        assert_eq!(command.highlighted(), Some(&"calendar"));
    }

    #[test]
    fn the_pointer_highlights_an_enabled_command_and_a_press_runs_it() {
        let rows = fixture();
        let mut command = fresh(&rows);
        let out = command.apply(&rows, 0.0, Input::Hover("profile"));
        assert_eq!(out.highlight, Some(Reason::Hover));
        assert!(out.effects.is_empty(), "the pointer is on it already");
        let out = command.apply(&rows, 0.0, Input::Hover("calculator"));
        assert_eq!(
            (out.handled, command.highlighted()),
            (false, Some(&"profile"))
        );
        let out = command.apply(&rows, 0.0, Input::Press("billing"));
        assert_eq!(out.run, Some("billing"));
        let out = command.apply(&rows, 0.0, Input::Press("calculator"));
        assert_eq!(
            (out.handled, out.run),
            (true, None),
            "a disabled command runs nothing"
        );
    }

    #[test]
    fn a_pending_command_runs_once_and_others_run_meanwhile() {
        let rows = fixture();
        let mut command = fresh(&rows);
        let out = command.apply(&rows, 0.0, key(KeyName::Enter));
        assert_eq!(out.run, Some("calendar"));
        let _ = command.apply(&rows, 0.0, Input::Action(Action::Started("calendar")));
        assert!(command.is_pending(&"calendar"));
        let again = command.apply(&rows, 0.0, Input::Action(Action::Run(Some("calendar"))));
        assert_eq!(again.run, None);
        let other = command.apply(&rows, 0.0, Input::Action(Action::Run(Some("profile"))));
        assert_eq!(other.run, Some("profile"));
        let finished = Action::Finished {
            key: "calendar",
            failed: false,
        };
        let _ = command.apply(&rows, 0.0, Input::Action(finished));
        assert!(!command.is_pending(&"calendar"));
        let out = command.apply(&rows, 0.0, Input::Action(Action::Run(None)));
        assert_eq!(out.run, Some("calendar"));
    }

    #[test]
    fn a_failure_stays_until_the_command_runs_again_and_leaves_others_pending() {
        let rows = fixture();
        let mut command = fresh(&rows);
        for started in ["profile", "settings"] {
            let _ = command.apply(&rows, 0.0, Input::Action(Action::Started(started)));
        }
        let failed = Action::Finished {
            key: "profile",
            failed: true,
        };
        let _ = command.apply(&rows, 0.0, Input::Action(failed));
        assert_eq!(command.failed(), Some(&"profile"));
        assert!(command.is_pending(&"settings"));
        let out = command.apply(&rows, 0.0, Input::Press("profile"));
        assert_eq!((out.run, command.failed()), (Some("profile"), None));
    }

    #[test]
    fn a_command_with_a_page_opens_it_and_backspace_goes_back_with_the_text() {
        let rows = fixture();
        let mut command = fresh(&rows);
        let _ = command.apply(&rows, 0.0, typed("them"));
        assert_eq!(command.highlighted(), Some(&"theme"));
        let out = command.apply(&rows, 0.0, key(KeyName::Enter));
        assert_eq!(out.run, None, "opening a page runs no action");
        assert_eq!(out.pages, Some(Reason::Press));
        assert_eq!(out.query, Some(Reason::Press));
        assert_eq!(out.editor.as_deref(), Some(""));
        assert_eq!(out.highlight, Some(Reason::Press));
        assert_eq!(command.pages().collect::<Vec<_>>(), [&"theme"]);
        assert_eq!(command.query(), "");
        assert_eq!(listed(&command, &rows), ["light", "dark", "system"]);
        assert_eq!(command.highlighted(), Some(&"light"));

        let out = command.apply(&rows, 0.0, key(KeyName::Backspace));
        assert_eq!(out.pages, Some(Reason::Back));
        assert_eq!(out.editor.as_deref(), Some("them"));
        assert_eq!(command.page(), None);
        assert_eq!(command.query(), "them");
        assert_eq!(command.highlighted(), Some(&"theme"));
        let out = command.apply(&rows, 0.0, key(KeyName::Backspace));
        assert!(!out.handled, "Backspace with text deletes it");
    }

    #[test]
    fn going_back_reports_the_new_highlight_as_back_not_as_a_removal() {
        let rows = fixture();
        let mut command = fresh(&rows);
        let _ = command.apply(&rows, 0.0, typed("change"));
        let _ = command.apply(&rows, 0.0, key(KeyName::Enter));
        let _ = command.apply(&rows, 0.0, key(KeyName::Down));
        let out = command.apply(&rows, 0.0, key(KeyName::Down));
        assert_eq!(
            (command.highlighted(), out.highlight),
            (Some(&"system"), Some(Reason::Navigation))
        );
        let out = command.apply(&rows, 0.0, key(KeyName::Backspace));
        assert_eq!(
            (command.highlighted(), out.highlight),
            (Some(&"theme"), Some(Reason::Back))
        );
    }

    #[test]
    fn escape_clears_the_text_then_goes_back_then_leaves_the_key() {
        let rows = fixture();
        let mut command = fresh(&rows);
        let _ = command.apply(&rows, 0.0, Input::Action(Action::SetPages(vec!["theme"])));
        let _ = command.apply(&rows, 0.0, typed("da"));
        let out = command.apply(&rows, 0.0, key(KeyName::Escape));
        assert!(out.handled);
        assert_eq!(
            (out.query, out.editor.as_deref()),
            (Some(Reason::Escape), Some(""))
        );
        assert_eq!(listed(&command, &rows).len(), 3);
        let out = command.apply(&rows, 0.0, key(KeyName::Escape));
        assert_eq!(out.pages, Some(Reason::Escape));
        assert_eq!(command.highlighted(), Some(&"calendar"));
        let out = command.apply(&rows, 0.0, key(KeyName::Escape));
        assert!(!out.handled, "left to a dialog around the list");
    }

    #[test]
    fn a_shortcut_runs_its_command_whatever_page_or_text_hides_it() {
        let rows = fixture();
        let mut command = fresh(&rows);
        let _ = command.apply(&rows, 0.0, typed("cal"));
        let out = command.apply(&rows, 0.0, Input::Shortcut("settings"));
        assert_eq!(out.run, Some("settings"));
        let out = command.apply(&rows, 0.0, Input::Shortcut("light"));
        assert_eq!(out.run, Some("light"));
        let out = command.apply(&rows, 0.0, Input::Shortcut("theme"));
        assert_eq!(out.pages, Some(Reason::Shortcut));
    }

    #[test]
    fn rows_that_keep_the_highlighted_command_keep_the_highlight() {
        let row = |key| command(key, key);
        let mut rows = vec![row("Alpha"), row("Beta")];
        let mut command = fresh(&rows);
        let out = command.apply(&rows, 0.0, Input::Action(Action::Highlight(Some("Beta"))));
        assert_eq!(out.highlight, Some(Reason::App));
        rows = vec![row("Gamma"), row("Beta")];
        let out = command.apply(&rows, 0.0, Input::Synchronize);
        assert_eq!(
            (command.highlighted(), out.highlight),
            (Some(&"Beta"), None)
        );
        rows = vec![row("Gamma")];
        assert_eq!(command.presentation(&rows).highlighted(), Some(0));
        let out = command.apply(&rows, 0.0, Input::Synchronize);
        assert_eq!(
            (command.highlighted(), out.highlight),
            (Some(&"Gamma"), Some(Reason::Removed))
        );
    }

    #[test]
    fn the_app_highlights_only_a_listed_enabled_command() {
        let rows = fixture();
        let mut command = fresh(&rows);
        for key in ["calculator", "light", "nothing"] {
            let out = command.apply(&rows, 0.0, Input::Action(Action::Highlight(Some(key))));
            assert!(!out.handled, "{key}");
        }
        let out = command.apply(&rows, 0.0, Input::Action(Action::Highlight(None)));
        assert_eq!(
            (command.highlighted(), out.highlight),
            (None, Some(Reason::App))
        );
    }

    #[test]
    fn the_count_is_said_half_a_second_after_the_text_changes() {
        let rows = fixture();
        let mut command = fresh(&rows);
        let said = |out: Outcome<&'static str>| out.effects;
        let _ = command.apply(&rows, 0.0, typed("bil"));
        assert_eq!(command.next_wake(), Some(COUNT_DELAY));
        assert_eq!(said(command.apply(&rows, 0.4, Input::Synchronize)), []);
        let one = Announcement::ResultCount(NonZeroUsize::new(1).unwrap());
        assert_eq!(
            said(command.apply(&rows, 0.5, Input::Synchronize)),
            [Effect::Announce(one)]
        );
        let _ = command.apply(&rows, 1.0, typed("zzzz"));
        assert_eq!(
            said(command.apply(&rows, 1.5, Input::Synchronize)),
            [Effect::Announce(Announcement::NoResults)]
        );
        let _ = command.apply(&rows, 2.0, typed("  "));
        assert_eq!(command.next_wake(), None, "blank text says no count");
    }

    #[test]
    fn pending_is_said_once_a_second_after_a_command_starts() {
        let rows = fixture();
        let mut command = fresh(&rows);
        let _ = command.apply(&rows, 0.0, Input::Action(Action::Started("profile")));
        let _ = command.apply(&rows, 0.5, Input::Action(Action::Started("billing")));
        assert_eq!(command.next_wake(), Some(PENDING_DELAY));
        assert_eq!(command.apply(&rows, 0.9, Input::Synchronize).effects, []);
        let pending = [Effect::Announce(Announcement::Pending)];
        assert_eq!(
            command.apply(&rows, 1.0, Input::Synchronize).effects,
            pending
        );
        assert_eq!(command.apply(&rows, 3.0, Input::Synchronize).effects, []);
        for key in ["profile", "billing"] {
            let finished = Action::Finished { key, failed: false };
            let _ = command.apply(&rows, 3.0, Input::Action(finished));
        }
        let _ = command.apply(&rows, 4.0, Input::Action(Action::Started("profile")));
        assert_eq!(command.next_wake(), Some(4.0 + PENDING_DELAY));
    }

    #[test]
    fn keys_an_input_method_composes_are_its_own() {
        let rows = fixture();
        let mut command = fresh(&rows);
        let composing = Input::Key {
            press: KeyPress {
                key: KeyName::Down,
                mods: Mods::NONE,
                repeat: false,
                now: 0.0,
            },
            composing: true,
            page: NonZeroUsize::new(10).unwrap(),
        };
        assert!(!command.apply(&rows, 0.0, composing).handled);
        assert_eq!(command.highlighted(), Some(&"calendar"));
    }

    #[test]
    fn a_cleared_highlight_stays_cleared_until_a_key_and_enter_runs_nothing() {
        let rows = fixture();
        let mut command = fresh(&rows);
        let _ = command.apply(&rows, 0.0, Input::Action(Action::Highlight(None)));
        let _ = command.apply(&rows, 0.0, Input::Synchronize);
        assert_eq!(command.presentation(&rows).highlighted(), None);
        let out = command.apply(&rows, 0.0, key(KeyName::Enter));
        assert_eq!((out.handled, out.run), (true, None));
        let out = command.apply(&rows, 0.0, Input::Action(Action::Run(None)));
        assert_eq!(out.run, None, "the app's run is Enter's");
        let _ = command.apply(&rows, 0.0, key(KeyName::Down));
        assert_eq!(command.highlighted(), Some(&"calendar"));
        let _ = command.apply(&rows, 0.0, Input::Action(Action::Highlight(None)));
        let _ = command.apply(&rows, 0.0, typed("bil"));
        assert_eq!(command.highlighted(), Some(&"billing"));
    }

    #[test]
    fn with_the_filter_off_new_text_highlights_the_first_row_the_app_lists_for_it() {
        let row = |key| command(key, key);
        let mut rows = vec![row("Calendar"), row("Search Emoji")];
        let config = Config {
            filter: Filter::Off,
            ..Config::default()
        };
        let mut command = Command::new(&*rows, config);
        let _ = command.apply(&rows, 0.0, key(KeyName::Down));
        let out = command.apply(&rows, 0.0, typed("b"));
        assert_eq!(out.highlight, None, "the app's rows for the text decide");
        rows = vec![row("Brighter"), row("Calendar")];
        assert_eq!(command.presentation(&rows).highlighted(), Some(0));
        let out = command.apply(&rows, 0.0, Input::Synchronize);
        assert_eq!(
            (command.highlighted(), out.highlight),
            (Some(&"Brighter"), Some(Reason::Typing))
        );
    }

    #[test]
    fn new_pages_keep_the_text_kept_at_each_depth_and_the_same_pages_change_nothing() {
        let rows = fixture();
        let mut command = fresh(&rows);
        let _ = command.apply(&rows, 0.0, typed("them"));
        let _ = command.apply(&rows, 0.0, key(KeyName::Enter));
        for pages in [vec![], vec!["theme"]] {
            let _ = command.apply(&rows, 0.0, Input::Action(Action::SetPages(pages)));
        }
        let out = command.apply(&rows, 0.0, Input::Action(Action::Pop));
        assert_eq!(
            (command.query(), out.editor.as_deref()),
            ("them", Some("them"))
        );

        let mut command = fresh(&rows);
        let _ = command.apply(&rows, 0.0, Input::Hover("settings"));
        let out = command.apply(&rows, 0.0, Input::Action(Action::SetPages(vec![])));
        assert_eq!((out.changed, out.pages), (false, None));
        assert_eq!(command.highlighted(), Some(&"settings"));
    }

    #[test]
    fn going_back_after_the_app_adds_pages_puts_back_the_text_each_page_was_left_with() {
        let opener = |key, page| Row {
            page,
            opens: true,
            ..command(key, key)
        };
        let rows = vec![
            opener("theme", None),
            opener("appearance", Some("theme")),
            opener("palette", Some("appearance")),
            Row {
                page: Some("palette"),
                ..command("ocean", "ocean")
            },
        ];
        let mut command = fresh(&rows);
        let _ = command.apply(&rows, 0.0, typed("theme"));
        let _ = command.apply(&rows, 0.0, Input::Action(Action::Push("theme")));
        let _ = command.apply(&rows, 0.0, typed("palette"));
        let deeper = Action::SetPages(vec!["theme", "appearance"]);
        let _ = command.apply(&rows, 0.0, Input::Action(deeper));
        assert_eq!(command.highlighted(), Some(&"palette"));
        let _ = command.apply(&rows, 0.0, key(KeyName::Enter));
        assert_eq!(command.pages().count(), 3);

        let out = command.apply(&rows, 0.0, key(KeyName::Backspace));
        assert_eq!(out.editor.as_deref(), Some("palette"));
        let mut restored = vec![command.query().to_owned()];
        for _ in 0..2 {
            let _ = command.apply(&rows, 0.0, Input::Action(Action::Pop));
            restored.push(command.query().to_owned());
        }
        assert_eq!(restored, ["palette", "", "theme"]);
    }

    #[test]
    fn a_page_opened_again_from_inside_itself_lists_nothing() {
        let rows = fixture();
        let mut command = fresh(&rows);
        for _ in 0..2 {
            let _ = command.apply(&rows, 0.0, Input::Shortcut("theme"));
        }
        assert_eq!(command.pages().collect::<Vec<_>>(), [&"theme", &"theme"]);
        assert_eq!(listed(&command, &rows), Vec::<&str>::new());
        assert_eq!(command.highlighted(), None);
        let _ = command.apply(&rows, 0.0, key(KeyName::Backspace));
        assert_eq!(listed(&command, &rows), ["light", "dark", "system"]);
    }

    #[test]
    fn the_apps_run_with_no_key_runs_what_enter_would() {
        let row = |key| command(key, key);
        let before = [row("Calendar"), row("Search Emoji")];
        let after = [row("Search Emoji")];
        let mut command = fresh(&before);
        let mut by_enter = command.clone();
        let out = command.apply(&after[..], 0.0, Input::Action(Action::Run(None)));
        let enter = by_enter.apply(&after[..], 0.0, key(KeyName::Enter));
        assert_eq!(
            (out.run, enter.run),
            (Some("Search Emoji"), Some("Search Emoji"))
        );
    }

    #[test]
    fn a_due_count_lists_the_rows_once() {
        struct Counted<'a>(&'a [Row], std::cell::Cell<usize>);
        impl Collection for Counted<'_> {
            type Key = &'static str;
            fn len(&self) -> usize {
                self.0.len()
            }
            fn key(&self, index: usize) -> &'static str {
                self.0[index].key
            }
            fn label(&self, index: usize) -> Cow<'_, str> {
                Cow::Borrowed(self.0[index].label)
            }
        }
        impl Commands for Counted<'_> {
            fn page(&self, index: usize) -> Option<&'static str> {
                self.1.set(self.1.get() + 1);
                self.0[index].page
            }
        }
        let fixture = fixture();
        let rows = Counted(&fixture, std::cell::Cell::new(0));
        let mut command = Command::new(&rows, Config::default());
        let _ = command.apply(&rows, 0.0, typed("bil"));
        rows.1.set(0);
        let out = command.apply(&rows, 1.0, Input::Synchronize);
        assert_eq!(out.effects.len(), 1, "the count");
        assert_eq!(rows.1.get(), fixture.len());
    }
}
