//! Suggestions at the caret after a trigger such as `@`, `/` or `#`. Typing a trigger opens a
//! list of suggestions, the text between the trigger and the caret (the query) narrows it, the
//! arrows move a highlight, and Enter or Tab replaces the trigger and the query with the
//! choice. ⌘Enter and Control+Enter do nothing while the list is open, so an app's submit waits
//! until it closes. Escape dismisses a match, and the shortcut reopens it.
//!
//! The machine follows a text field it doesn't own. The host passes the field's text, caret and
//! composition ([`Field`]) with every input, and carries out what the [`Outcome`] asks,
//! such as a [`Write`] that replaces a range of the text, a [`Selection`] for the app to answer
//! or a load to run. Every offset is a byte offset on a `char` boundary of the field's text.
//!
//! A [`Trigger`] lists [`Items::Data`] or [`Items::Loader`] items. An [`Item`] can ask for
//! [`Argument`]s once chosen. Tab accepts the highlighted suggestion or the typed text and
//! moves to the next argument, Enter finishes once only optional arguments are left, and
//! Backspace past an argument's start goes back to the one before. [`TriggerMenu::hint`] says
//! what is left, for ghost text at the caret.
//!
//! Ported from vercel's `TriggerMenu` (`packages/core/src/components/trigger-menu/`). These
//! choices differ:
//!
//! - Offsets are bytes. Vercel counts UTF-16 code units. [`Trigger::max_length`] and
//!   [`look_behind`] still count UTF-16 code units, as vercel does, so the same text matches in
//!   both. A full-width trigger is three bytes, so [`Found::query_start`] says where its query
//!   starts.
//! - Vercel's default query pattern is the regular expression `/[\p{L}\p{N}\p{M}_\-.]/u`. Here
//!   it is [`QueryChars::Default`], which reads every `char` as Node 24 reads that expression
//!   when built with Rust 1.99. Older toolchains read the letters Unicode 17.0 added as no
//!   query's. A custom pattern is a predicate, [`QueryChars::Custom`], which sees whole
//!   `char`s. Vercel's scan back from the caret also tests each half of a surrogate pair, so a
//!   custom pattern that matches a lone surrogate there lets the scan go on where a predicate
//!   decides for the whole `char`.
//! - Vercel diffs the field's old and new text in UTF-16 code units. [`Edit::between`] diffs
//!   whole `char`s, so an edit of a `char` outside the Basic Multilingual Plane starts at that
//!   `char`.
//! - Vercel keeps each argument's start where it was across edits. Here an edit before the
//!   match moves the match and its argument starts along. An edit that reaches into the
//!   trigger, the chosen item or an accepted argument ends argument entry. If the user made it,
//!   or pressed Backspace across several argument starts, the argument that holds the caret
//!   takes over, or else the match at the caret. A trigger that continues lists again after
//!   its chosen item, and an edit that reaches that item's text ends that list. If the user
//!   made it and the caret is past the item, the match at the caret takes over.
//! - An edit that isn't the user's never opens the list. A load that lands after it keeps a
//!   closed list closed until the user edits or something else opens it. Vercel opens it for a
//!   match that is already current, as when the app's edit narrows a query that listed nothing.
//! - Time is an input. The host calls [`Input::Tick`] at [`TriggerMenu::next_wake`]. A loader
//!   waits 150 ms after typing, as in vercel, and the status is said 350 ms after the last
//!   change.
//! - The app's `onSelect` runs between two inputs. The [`Outcome::selection`] asks, and
//!   [`Input::Selected`] answers with the default text, other text or nothing, as vercel's
//!   `details.insert` and `details.preventDefault` do. An item has no `onSelect` of its own.
//! - The app can edit the field while it answers a selection. Its edit moves the choice's range
//!   when it lies wholly before or after it. An edit that reaches into the range drops the
//!   choice's write, so the app's text stands. Vercel writes at the range it found before
//!   `onSelect` ran.
//! - `onOpenChange` hears [`Outcome::open`]. Vercel's `details.cancel()` is
//!   [`Input::Refused`]. A refused close for Escape, an outside press, focus leaving, the
//!   window's blur or the app's close puts the match, the query, the rows and the highlight
//!   back. Vercel ends the match before it asks, so its list stays open with no match. A refused
//!   close keeps a match that is still current open, and one that an edit, a caret move or a
//!   choice ended stays closed.
//! - A disabled item is never chosen, as vercel's docs say of `disabled`. Vercel's argument
//!   code accepts a highlighted disabled suggestion with Enter or Tab.
//! - The status is data, [`Message`], whose `Display` is vercel's English text.
//! - Items have no icons, and there are no composed items, so a trigger lists data or a
//!   loader. Loader errors carry no value, and the status reads [`Status::Error`].
//! - A loader is named by [`Load::trigger`] and [`Load::argument`], and the host runs it.
//! - A dismissal, [`Input::Dismiss`], carries whether the app lets it close now, as
//!   [`popup::Input::Dismiss`](crate::popup::Input::Dismiss) does. Escape while the list is
//!   open is one, so the host sends [`Input::Dismiss`] for it, as vercel's popup layer hears
//!   it.
//! - ⌘ is [`Mods::primary`], as in [`command`](crate::command), so Ctrl with an arrow on
//!   Windows and Linux stays the editor's, where vercel moves the highlight. The Emacs keys
//!   Control+N and Control+P on Apple platforms are left out.
//! - The host matches the shortcut and sends [`Input::Shortcut`].
//! - The argument values the default text joins are each chosen suggestion's key as
//!   `Display` writes it, or the typed text, as vercel joins `itemKey(value)`. They keep the
//!   order the arguments were accepted in. JavaScript lists an argument named by an integer
//!   first.
//! - [`Filter::Contains`] folds case but not accents, as in [`combobox`].
//!   Vercel folds both.
//! - A token in the text is the host's, which answers a choice with [`Insertion::Nothing`] and
//!   inserts one itself. The host reads its label to the menu as U+FFFC, as vercel's Token
//!   Input does, and the bytes left over as NUL. A query never holds either, whatever
//!   [`QueryChars::Custom`] accepts, so a token always ends one. Vercel's `pattern` decides.
//! - With [`Trigger::max_visible`], a group label none of whose items are listed and a
//!   separator with no listed item on one side are left out. Vercel keeps an empty group, and
//!   a trailing separator when the cap cuts nothing.
//! - Vercel's `type` option, a pending token from an `onSelect` Promise, `waitUntil` and
//!   `pendingAnnouncement`, `onOpenChangeComplete`, the `status` option, CSS custom
//!   properties, `data-*` attributes, `render`, a portal `container` and editor adapters are
//!   left out.
//!
//! Each input costs what it reads. Finding a match reads at most [`look_behind`] UTF-16 code
//! units before the caret for each trigger ([`find_match`]), an edit moves each dismissed match
//! in O(1), and listing the level's items filters each item's label and keywords, O(items ×
//! label × query) `char`s, once per input that changes the level, the query or the items.
//! Every key, hover and press costs O(listed items) on top.
//!
//! `TriggerMenu<K>` is `Send` and `Sync` when `K` is.
//!
//! # Example
//!
//! ```
//! use ui_behaviors::trigger_menu::{Author, Edit, Field, Input, Item, Items, Trigger, TriggerMenu};
//! use ui_behaviors::trigger_menu::{Config, Insertion};
//! use ui_behaviors::{KeyName, KeyPress, Mods};
//!
//! let people = Items::Data(vec![Item::new("ada", "Ada").into(), Item::new("bob", "Bob").into()]);
//! let mut menu = TriggerMenu::new(vec![Trigger::new("@", people)], Config::default());
//!
//! let field = Field { text: "hi @b", caret: Some(5), composing: false };
//! let edit = Edit::between("hi @", "hi @b");
//! let out = menu.apply(field, 0.0, Input::Edited { edit, by: Author::User });
//! assert!(out.open.is_some_and(|change| change.open));
//! assert_eq!(menu.query(), "b");
//!
//! let enter = KeyPress { key: KeyName::Enter, mods: Mods::NONE, repeat: false, now: 0.1 };
//! let out = menu.apply(field, 0.1, Input::Key(enter));
//! let selection = out.selection.expect("Enter chose Bob");
//! assert_eq!((selection.key, selection.text.as_str()), ("bob", "@Bob "));
//!
//! let out = menu.apply(field, 0.1, Input::Selected(Insertion::Default));
//! let write = out.write.expect("the default text");
//! assert_eq!((write.range, write.text.as_str()), (3..5, "@Bob "));
//! assert!(!menu.is_open());
//! ```

mod matching;

pub use matching::{Found, at_boundary, find_match, look_behind, valid_query};

use std::borrow::Cow;
use std::fmt::{self, Debug, Display};
use std::hash::Hash;
use std::ops::Range;
use std::time::Duration;

use self::matching::{Dismissed, map_dismissed, window_start};
use crate::async_options::{self, AsyncOptions, Page, Request, RequestId, Status};
use crate::combobox::{self, Filter, Presentation};
use crate::{Collection, KeyName, KeyPress, Mods, RowKind};

/// How long typing must pause before a loader runs, vercel's 150 ms.
pub const LOAD_DEBOUNCE: Duration = Duration::from_millis(150);

/// Seconds after the last change that the status is said, vercel's 350 ms.
pub const STATUS_DELAY: f64 = 0.35;

/// How far PageUp and PageDown move the highlight, vercel's `PAGE`.
pub const PAGE: usize = 10;

/// Where a match may start.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Boundary {
    /// The field's first byte only, so a leading space escapes it.
    Start,
    /// The start of a line.
    Line,
    /// The start, after a space, or after an opening bracket or quote or an object replacement
    /// (U+FFFC).
    #[default]
    Word,
    /// Anywhere, mid-word too.
    Anywhere,
}

/// Whether a query may hold spaces, vercel's `spaces`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Spaces {
    /// A space ends the query.
    #[default]
    No,
    /// Single spaces join words. Two in a row end the query.
    Yes,
    /// Single spaces join at most this many words, as in `@next Wednesday`. `Words(0)` takes
    /// no query at all, as vercel's `spaces: 0` takes none.
    Words(usize),
}

/// Which `char`s a query may hold besides spaces, vercel's `pattern`.
#[derive(Clone, Copy, Debug, Default)]
pub enum QueryChars {
    /// Letters, numbers, marks, `_`, `-` and `.`, as vercel's `/[\p{L}\p{N}\p{M}_\-.]/u`.
    #[default]
    Default,
    /// The app's test of one `char`. A query never holds U+FFFC or NUL, whatever it says, so
    /// a host can write them in a token's place.
    Custom(fn(char) -> bool),
}

/// What choosing an item does once it and its arguments are chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum After {
    /// The menu closes.
    #[default]
    Compose,
    /// The menu stays open and lists the same trigger's items for the text typed after the
    /// inserted text.
    Continue,
    /// The menu closes and asks the host to submit the field ([`Outcome::submit`]). Tab never
    /// submits.
    Submit,
}

/// One suggestion.
#[derive(Clone, Debug)]
pub struct Item<K> {
    /// What the app gets back when it is chosen. Unique among the items a level lists.
    pub key: K,
    /// What the list shows, the filter matches and the default text inserts.
    pub label: String,
    /// More words the filter matches.
    pub keywords: Vec<String>,
    /// It can be highlighted, as the listbox pattern asks, but not chosen.
    pub disabled: bool,
    /// What choosing it does once its arguments are chosen.
    pub after: After,
    /// What it asks for, in order, once chosen, as in `/model <name>`.
    pub arguments: Vec<Argument<K>>,
}

impl<K> Item<K> {
    /// An enabled item with no keywords and no arguments that closes the menu once chosen.
    pub fn new(key: K, label: impl Into<String>) -> Self {
        Item {
            key,
            label: label.into(),
            keywords: Vec::new(),
            disabled: false,
            after: After::Compose,
            arguments: Vec::new(),
        }
    }
}

/// An item, a labelled group of items, or a line between them.
#[derive(Clone, Debug)]
pub enum Entry<K> {
    /// One suggestion.
    Item(Item<K>),
    /// Suggestions under a label.
    Group {
        /// The group's name, which a reader hears for its items.
        label: String,
        /// Its items.
        items: Vec<Item<K>>,
    },
    /// A line between items. One with no item on one side of it is not listed.
    Separator,
}

impl<K> From<Item<K>> for Entry<K> {
    fn from(item: Item<K>) -> Self {
        Entry::Item(item)
    }
}

/// Where a level's suggestions come from.
#[derive(Clone, Debug)]
pub enum Items<K> {
    /// These entries, filtered by the trigger's [`Trigger::filter`] as the query changes.
    Data(Vec<Entry<K>>),
    /// The host loads entries for each query once typing pauses ([`Outcome::load`]) and hands
    /// them back with [`Input::Loaded`]. They are listed as loaded, with no filter.
    Loader,
}

/// Something an item asks for once chosen, as a Discord command's options.
#[derive(Clone, Debug)]
pub struct Argument<K> {
    /// The name it is reported under in [`Selection::arguments`].
    pub name: String,
    /// The ghost text shown at the caret until it is typed. `None` shows `<name>`.
    pub hint: Option<String>,
    /// Whether Enter can finish the item without it. A required argument with no value takes
    /// no Enter or Tab.
    pub required: bool,
    /// Suggestions for it. `None` is free text, and no list shows.
    pub items: Option<Items<K>>,
    /// Whether typed text that is no suggestion is its value. Defaults to true.
    pub allow_custom_value: bool,
}

impl<K> Argument<K> {
    /// An optional free-text argument with no hint.
    pub fn new(name: impl Into<String>) -> Self {
        Argument {
            name: name.into(),
            hint: None,
            required: false,
            items: None,
            allow_custom_value: true,
        }
    }
}

/// The app's own text for a chosen item, vercel's `insert`. It gets the item, the match it
/// replaces and the arguments by name.
pub type InsertText<K> = fn(&Item<K>, &Match, &[(String, String)]) -> String;

/// A trigger says what starts a match, where, which queries it takes and what it lists.
#[derive(Clone, Debug)]
pub struct Trigger<K> {
    /// The text that starts a match, such as `@`, `/`, `#`, or several `char`s as `[[`. An empty text
    /// never matches.
    pub text: String,
    /// Where a match may start. Defaults to [`Boundary::Word`].
    pub boundary: Boundary,
    /// Whether the query may hold spaces. Defaults to [`Spaces::No`].
    pub spaces: Spaces,
    /// Which `char`s a query may hold. Defaults to [`QueryChars::Default`].
    pub query_chars: QueryChars,
    /// The longest query in UTF-16 code units, as vercel counts it. Defaults to 50.
    pub max_length: usize,
    /// What it lists.
    pub items: Items<K>,
    /// How the query narrows data items, and an argument's data items. Loaded items are listed
    /// as loaded. Defaults to [`Filter::Contains`].
    pub filter: Filter,
    /// How many items it lists at most, vercel's `maxVisible`: the first ones `filter` keeps or
    /// the loader brings, with the group labels and separators before the last. It caps the
    /// suggestions of its items' arguments too. `None`, the default, lists them all.
    pub max_visible: Option<usize>,
    /// The text that replaces the match once an item is chosen. `None` is the trigger, the
    /// label and each argument's value, joined by spaces, and a space after.
    pub insert: Option<InsertText<K>>,
}

impl<K> Trigger<K> {
    /// A trigger with a word boundary, no spaces, the default query `char`s,
    /// 50 code units, the contains filter, every item listed and the default text.
    pub fn new(text: impl Into<String>, items: Items<K>) -> Self {
        Trigger {
            text: text.into(),
            boundary: Boundary::Word,
            spaces: Spaces::No,
            query_chars: QueryChars::Default,
            max_length: 50,
            items,
            filter: Filter::Contains,
            max_visible: None,
            insert: None,
        }
    }
}

/// How the menu lists and moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    /// The first enabled match is highlighted, so Enter and Tab choose it. A reader hears the
    /// highlight only once an arrow moves it ([`TriggerMenu::active_descendant`]), so typed
    /// `char`s keep being echoed. Defaults to true.
    pub auto_highlight: bool,
    /// The arrows wrap from the last item to the first. PageUp and PageDown stop at the ends.
    /// Defaults to true.
    pub looping: bool,
    /// The host shows a message while nothing matches, vercel's empty part, so the list stays
    /// open with no items. Defaults to false, and the list closes while nothing matches and
    /// nothing loads.
    pub empty_part: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            auto_highlight: true,
            looping: true,
            empty_part: false,
        }
    }
}

/// The field as it is now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Field<'a> {
    /// Its text.
    pub text: &'a str,
    /// The caret's byte offset, or `None` while the field is unfocused or has a selection. An
    /// offset past the text or inside a `char` reads as `None`.
    pub caret: Option<usize>,
    /// An input method is composing. Edits move dismissed matches but open nothing, and keys
    /// and the shortcut are left alone, until it commits.
    pub composing: bool,
}

/// One edit, which replaced the bytes of the old text in `range` with `inserted` bytes that
/// start at `range.start` in the new text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    /// What was replaced, in bytes of the text before the edit.
    pub range: Range<usize>,
    /// How many bytes replaced it.
    pub inserted: usize,
}

impl Edit {
    /// The edit that turns `before` into `after`. The `char`s both start with and end with
    /// stay, and what is between them was replaced, as vercel's `textDiff`. Costs O(before +
    /// after).
    pub fn between(before: &str, after: &str) -> Edit {
        let start: usize = before
            .chars()
            .zip(after.chars())
            .take_while(|(a, b)| a == b)
            .map(|(a, _)| a.len_utf8())
            .sum();
        let room = before.len().min(after.len()) - start;
        let mut end = 0;
        for (a, b) in before.chars().rev().zip(after.chars().rev()) {
            if a != b || end + a.len_utf8() > room {
                break;
            }
            end += a.len_utf8();
        }
        Edit {
            range: start..before.len() - end,
            inserted: after.len() - end - start,
        }
    }
}

/// Who made an edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Author {
    /// A person typing or pasting. Only their edits open the menu.
    User,
    /// The app's code, a collaborator or an undo the menu didn't make, vercel's `user: false`.
    /// It can move or close a match and never opens one. A load that lands after it opens none
    /// either, until the user edits or something else opens the list.
    App,
}

/// A trigger and the text after it, up to the caret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    /// The trigger's text, as [`Trigger::text`] spells it, so `@` for a typed ＠.
    pub trigger: String,
    /// Where the typed trigger starts.
    pub start: usize,
    /// The caret, where the query ends.
    pub end: usize,
    /// The text between the trigger and the caret.
    pub query: String,
}

/// Why the menu opened or closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenReason {
    /// The user's edit.
    InputChange,
    /// The caret left the match, or Home or End moved it.
    CaretMove,
    /// An item was chosen.
    ItemPress,
    /// Escape.
    EscapeKey,
    /// A press outside the field and the list.
    OutsidePress,
    /// Focus left the field and the list.
    FocusOut,
    /// The window lost focus.
    WindowBlur,
    /// The app, through [`Input::Open`], [`Input::SetOpen`], [`Input::Close`] or [`Input::Insert`].
    Imperative,
    /// The shortcut reopened a match.
    Shortcut,
}

/// Why the query changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueryReason {
    /// The user's edit, or the shortcut.
    InputChange,
    /// An item or an argument was chosen, which starts the next query.
    ItemPress,
    /// The app reopened a match.
    Imperative,
}

/// A dismissal the user makes, which the app may refuse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dismissal {
    /// Escape while the list is open. It also dismisses the match, which stays closed until the
    /// shortcut reopens it or its trigger is deleted or retyped.
    EscapeKey,
    /// A press outside the field and the list.
    OutsidePress,
    /// Focus left the field and the list.
    FocusOut,
    /// The window lost focus.
    WindowBlur,
}

impl From<Dismissal> for OpenReason {
    fn from(reason: Dismissal) -> Self {
        match reason {
            Dismissal::EscapeKey => OpenReason::EscapeKey,
            Dismissal::OutsidePress => OpenReason::OutsidePress,
            Dismissal::FocusOut => OpenReason::FocusOut,
            Dismissal::WindowBlur => OpenReason::WindowBlur,
        }
    }
}

/// How the host answered a [`Selection`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Insertion {
    /// [`Selection::text`] replaces the match.
    Default,
    /// This text replaces the match instead, vercel's `details.insert`.
    Text(String),
    /// Nothing is written, vercel's `details.preventDefault()`.
    Nothing,
}

/// What the host tells the menu.
#[derive(Clone, Debug)]
pub enum Input<'a, K> {
    /// The field's text changed by `edit`, and [`Field`] holds the text after it. Never the
    /// menu's own [`Write`], which the menu already counted.
    Edited {
        /// What changed.
        edit: Edit,
        /// Who changed it.
        by: Author,
    },
    /// The caret moved with no edit, or the field lost focus ([`Field::caret`] is `None`).
    CaretMoved,
    /// A key went down in the field. The arrows, PageUp and PageDown move the highlight while
    /// the list is open, Enter and Tab choose, Escape dismisses a match whose list is closed,
    /// and Home and End close the menu and are left to the field.
    Key(KeyPress<'a>),
    /// The shortcut, Control+Space by default, went down in the field. It reopens the match at
    /// the caret, a dismissed one too.
    Shortcut,
    /// The user asks to dismiss the open list. `dismissible` is whether the app lets it close
    /// now. A refused Escape or outside press comes back in [`Outcome::refused`].
    Dismiss {
        /// Why it would close.
        reason: Dismissal,
        /// Whether the app lets it close now.
        dismissible: bool,
    },
    /// The pointer moved onto the item with this key, which takes the highlight.
    Hover(K),
    /// The item with this key was pressed, and it is chosen as Enter chooses it. A disabled
    /// item, or one not listed, is not chosen.
    Press(K),
    /// The answer to the [`Outcome::selection`] the last input asked for. An app's edit before
    /// it, [`Input::Edited`] by [`Author::App`], moves the choice's range when it lies wholly
    /// before or after it, and drops the choice's write when it reaches into it. An edit that
    /// changes no text leaves the choice as it was. Any other input first drops an unanswered
    /// selection.
    Selected(Insertion),
    /// The app refused the [`Outcome::open`] the last input reported. A refused opening stays
    /// closed. A refused close puts the list back as it was while the match is still current,
    /// or after Escape, an outside press, focus leaving, the window's blur or the app's close,
    /// which bring the match back. A close after an edit, a caret move or a choice that ended
    /// the match stays.
    Refused,
    /// The controller's `open`, which types the trigger at the caret, unless a match for it is
    /// there, and opens the match. `None` is the first trigger. The host focuses the field
    /// first. A field with no caret opens nothing.
    Open {
        /// The trigger to open.
        trigger: Option<&'a str>,
    },
    /// The controller's `setOpen`. `false` ends the match without dismissing it, and `true`
    /// opens the current match, or the match at the caret.
    SetOpen(bool),
    /// The controller's `close`, which ends the match without dismissing it, so typing in it opens
    /// it again.
    Close,
    /// The controller's `insert`. This text replaces the current match and closes the menu,
    /// or goes in at the caret with no match.
    Insert(&'a str),
    /// The request [`Outcome::load`] started ended. Its entries land only if it is still the
    /// current request.
    Loaded {
        /// The request.
        id: RequestId,
        /// The entries, or a failure.
        result: Result<Vec<Entry<K>>, ()>,
    },
    /// The clock reached [`TriggerMenu::next_wake`], so a load starts or the status is said.
    Tick,
}

/// Text that replaces a range of the field. The host writes it as one undo step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Write {
    /// What it replaces, in bytes of the text the input came with.
    pub range: Range<usize>,
    /// What replaces it. The caret goes after it.
    pub text: String,
}

/// An item chosen with every argument it needs, for the app's `onSelect`. The host answers
/// with [`Input::Selected`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection<K> {
    /// The item's key.
    pub key: K,
    /// The item's label.
    pub label: String,
    /// The match the insertion replaces, the caret as its end.
    pub matched: Match,
    /// The arguments' values by name, in the order they were accepted.
    pub arguments: Vec<(String, String)>,
    /// The range of the field the insertion replaces.
    pub range: Range<usize>,
    /// The default text, which is [`Trigger::insert`]'s, or the trigger, the label and the argument
    /// values joined by spaces, and a space after.
    pub text: String,
    /// What the item does next.
    pub after: After,
    /// Tab chose it, so [`After::Submit`] doesn't submit.
    pub tab: bool,
}

/// The list opened or closed, for the app's `onOpenChange`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenChange {
    /// Whether it is open now.
    pub open: bool,
    /// Why.
    pub reason: OpenReason,
    /// The current match's trigger, or `None` once it ended.
    pub trigger: Option<String>,
}

/// The query changed while a match is current, for the app's `onQueryChange`. The query that
/// empties as a match ends is not reported.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueryChange {
    /// The new query.
    pub query: String,
    /// Why.
    pub reason: QueryReason,
    /// The match's trigger.
    pub trigger: String,
    /// The argument being typed, by name.
    pub argument: Option<String>,
}

/// A load for the host to run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Load {
    /// The request's token and query.
    pub request: Request,
    /// The trigger whose level loads, by index.
    pub trigger: usize,
    /// The argument whose items load, by name, or `None` for the trigger's own items.
    pub argument: Option<String>,
}

/// What one input did, for the host to carry out.
#[must_use = "write `write`, answer `selection`, run `load`, and tell the app of the rest"]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome<K> {
    /// The menu took the key, so the host stops it there.
    pub handled: bool,
    /// Text for the host to write.
    pub write: Option<Write>,
    /// A chosen item. The host asks the app and answers with [`Input::Selected`].
    pub selection: Option<Selection<K>>,
    /// The list opened or closed.
    pub open: Option<OpenChange>,
    /// The query changed.
    pub query: Option<QueryChange>,
    /// The app refused this dismissal, an Escape or an outside press, for its
    /// `onDismissAttempt`. A refused focus-out or window blur is refused without it.
    pub refused: Option<Dismissal>,
    /// A load to run now.
    pub load: Option<Load>,
    /// A request to stop. Its result would be refused anyway.
    pub abort: Option<RequestId>,
    /// The chosen item asks the host to submit the field.
    pub submit: bool,
    /// Something a view reads changed.
    pub changed: bool,
}

impl<K> Default for Outcome<K> {
    fn default() -> Self {
        Outcome {
            handled: false,
            write: None,
            selection: None,
            open: None,
            query: None,
            refused: None,
            load: None,
            abort: None,
            submit: false,
            changed: false,
        }
    }
}

/// What the status says, vercel's status text as data. `Display` writes vercel's English.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Message {
    /// Nothing, since no match is current.
    #[default]
    Silent,
    /// Items load, and the status says "Loading".
    Loading,
    /// The list is closed while an argument is typed. The status says the name and the hint,
    /// as `model. <effort>`.
    Argument {
        /// The argument's name.
        name: String,
        /// What [`TriggerMenu::hint`] shows.
        hint: String,
    },
    /// Nothing matches, and the status says "No matches".
    NoMatches,
    /// "3 suggestions. Up and Down to choose, Enter to insert", and ", Tab for the next" while
    /// an argument is typed.
    Suggestions {
        /// How many items are listed.
        count: usize,
        /// An argument is typed, so Tab moves to the next one.
        tab_for_next: bool,
    },
}

impl Display for Message {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Message::Silent => Ok(()),
            Message::Loading => f.write_str("Loading"),
            Message::Argument { name, hint } => {
                f.write_str(async_options::javascript_trim(&format!("{name}. {hint}")))
            }
            Message::NoMatches => f.write_str("No matches"),
            Message::Suggestions {
                count,
                tab_for_next,
            } => {
                let noun = if *count == 1 {
                    "suggestion"
                } else {
                    "suggestions"
                };
                let next = if *tab_for_next {
                    ", Tab for the next"
                } else {
                    ""
                };
                write!(
                    f,
                    "{count} {noun}. Up and Down to choose, Enter to insert{next}"
                )
            }
        }
    }
}

/// What the status region holds, the last [`Message`] said. The same message said again ends
/// with a no-break space (U+00A0), so a reader hears it again.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Said {
    /// The message.
    pub message: Message,
    /// It repeats the message the region held, so the text ends with U+00A0.
    pub again: bool,
}

impl Display for Said {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.message, f)?;
        if self.again {
            f.write_str("\u{A0}")?;
        }
        Ok(())
    }
}

/// One row the list shows.
#[derive(Clone, Copy, Debug)]
pub enum Row<'a, K> {
    /// An item.
    Item {
        /// The item.
        item: &'a Item<K>,
        /// It holds the highlight.
        highlighted: bool,
        /// The byte ranges of its label the query matched, for the host to mark.
        matched: &'a [Range<usize>],
    },
    /// The label of the group whose items follow, up to the next label or separator.
    Group(&'a str),
    /// A line between items.
    Separator,
}

/// The suggestions after a trigger, following a field the host owns.
#[derive(Clone, Debug)]
pub struct TriggerMenu<K> {
    triggers: Vec<Trigger<K>>,
    config: Config,
    level: Option<Level<K>>,
    shown: Option<LevelId<K>>,
    dismissed: Vec<Dismissed>,
    open: bool,
    /// The last edit was the app's, and nothing opened the list since. A load that lands then
    /// keeps a closed list closed.
    app_edited: bool,
    query: String,
    hint: String,
    highlighted: Option<K>,
    navigated: bool,
    listing: Listing<K>,
    loader: AsyncOptions<Entry<K>, ()>,
    loading: Status,
    pending: Option<Pending>,
    said: Said,
    due: Option<(Message, f64)>,
    flipped: Option<Flip<K>>,
    revision: u64,
}

#[derive(Clone, Debug)]
struct Level<K> {
    rule: usize,
    matched: Match,
    trigger_end: usize,
    query_start: usize,
    item: Option<Item<K>>,
    starts: Vec<usize>,
    values: Vec<(String, String)>,
    continued: bool,
}

impl<K> Level<K> {
    fn from_found(found: Found) -> Self {
        Level {
            rule: found.trigger,
            matched: found.matched,
            trigger_end: found.query_start,
            query_start: found.query_start,
            item: None,
            starts: Vec::new(),
            values: Vec::new(),
            continued: false,
        }
    }

    fn argument(&self) -> Option<&Argument<K>> {
        let index = self.starts.len().checked_sub(1)?;
        self.item.as_ref()?.arguments.get(index)
    }

    fn follows_caret(&self) -> bool {
        self.item.is_some() || self.continued
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct LevelId<K> {
    rule: usize,
    item: Option<K>,
    arguments: usize,
    query_start: usize,
}

#[derive(Clone, Debug)]
struct Pending {
    rule: usize,
    trigger: String,
    /// `None` once an app's edit reached into it, which drops the choice's write.
    range: Option<Range<usize>>,
    text: String,
    after: After,
    tab: bool,
    at: usize,
}

#[derive(Clone, Debug)]
struct Flip<K> {
    was_open: bool,
    reason: OpenReason,
    highlighted: Option<K>,
    navigated: bool,
    ended: Option<Box<Ended<K>>>,
}

#[derive(Clone, Debug)]
struct Ended<K> {
    level: Level<K>,
    shown: Option<LevelId<K>>,
    query: String,
    hint: String,
    listing: Listing<K>,
    loader: AsyncOptions<Entry<K>, ()>,
    loading: Status,
    dismissed: usize,
}

#[derive(Clone, Debug)]
struct Listing<K> {
    rows: Presentation<RowKey<K>>,
    paths: Vec<Path>,
}

#[derive(Clone, Copy, Debug)]
enum Path {
    Item(usize, Option<usize>),
    Group(usize),
    Separator,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum RowKey<K> {
    Item(K),
    Group(usize),
    Separator(usize),
}

struct Flat<'a, K> {
    rows: Vec<(FlatRow<'a, K>, Path)>,
}

enum FlatRow<'a, K> {
    Item(&'a Item<K>),
    Group(&'a str),
    Separator,
}

impl<'a, K> Flat<'a, K> {
    fn new(entries: &'a [Entry<K>]) -> Self {
        let mut rows = Vec::new();
        for (index, entry) in entries.iter().enumerate() {
            match entry {
                Entry::Item(item) => rows.push((FlatRow::Item(item), Path::Item(index, None))),
                Entry::Group { label, items } => {
                    rows.push((FlatRow::Group(label), Path::Group(index)));
                    for (child, item) in items.iter().enumerate() {
                        rows.push((FlatRow::Item(item), Path::Item(index, Some(child))));
                    }
                }
                Entry::Separator => rows.push((FlatRow::Separator, Path::Separator)),
            }
        }
        Flat { rows }
    }
}

impl<K: Clone + Eq + Hash + Debug> Collection for Flat<'_, K> {
    type Key = RowKey<K>;

    fn len(&self) -> usize {
        self.rows.len()
    }

    fn key(&self, index: usize) -> RowKey<K> {
        match &self.rows[index].0 {
            FlatRow::Item(item) => RowKey::Item(item.key.clone()),
            FlatRow::Group(_) => RowKey::Group(index),
            FlatRow::Separator => RowKey::Separator(index),
        }
    }

    fn label(&self, index: usize) -> Cow<'_, str> {
        match &self.rows[index].0 {
            FlatRow::Item(item) => Cow::Borrowed(&item.label),
            FlatRow::Group(label) => Cow::Borrowed(label),
            FlatRow::Separator => Cow::Borrowed(""),
        }
    }

    fn disabled(&self, index: usize) -> bool {
        matches!(&self.rows[index].0, FlatRow::Item(item) if item.disabled)
    }

    fn row_kind(&self, index: usize) -> RowKind {
        match &self.rows[index].0 {
            FlatRow::Item(_) => RowKind::Choice,
            FlatRow::Group(_) => RowKind::GroupHeader,
            FlatRow::Separator => RowKind::Separator,
        }
    }
}

struct Step<'f, K> {
    field: Field<'f>,
    now: f64,
    out: Outcome<K>,
    opened: Option<OpenReason>,
    may_open: bool,
}

impl<K: Clone + Eq + Hash + Debug + Display> TriggerMenu<K> {
    /// A closed menu for `triggers`.
    pub fn new(triggers: Vec<Trigger<K>>, config: Config) -> Self {
        TriggerMenu {
            triggers,
            config,
            level: None,
            shown: None,
            dismissed: Vec::new(),
            open: false,
            app_edited: false,
            query: String::new(),
            hint: String::new(),
            highlighted: None,
            navigated: false,
            listing: Self::no_listing(),
            loader: new_loader(),
            loading: Status::Idle,
            pending: None,
            said: Said::default(),
            due: None,
            flipped: None,
            revision: 0,
        }
    }

    /// The triggers.
    pub fn triggers(&self) -> &[Trigger<K>] {
        &self.triggers
    }

    /// How it lists and moves.
    pub fn config(&self) -> Config {
        self.config
    }

    /// Whether the list is open.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// The current match's trigger, as [`Trigger::text`] spells it, open or not.
    pub fn trigger(&self) -> Option<&str> {
        self.level
            .as_ref()
            .map(|level| level.matched.trigger.as_str())
    }

    /// The text after the trigger, or after the current argument's start. Empty with no match.
    pub fn query(&self) -> &str {
        &self.query
    }

    /// The argument being typed, by name.
    pub fn argument(&self) -> Option<&str> {
        let level = self.level.as_ref()?;
        level.argument().map(|argument| argument.name.as_str())
    }

    /// The hints of the arguments left to type, joined by spaces, as ghost text at the caret:
    /// from the current argument while its query is empty, else from the next one. An argument
    /// with no hint shows `<name>`.
    pub fn hint(&self) -> &str {
        &self.hint
    }

    /// Whether the current level's loader waits, runs or failed. [`Status::Idle`] for data.
    pub fn loading(&self) -> Status {
        self.loading
    }

    /// What the status region says, for a polite live region.
    pub fn said(&self) -> &Said {
        &self.said
    }

    /// The current match, vercel's `getMatch`, with its trigger, its start, the caret as its end
    /// (`caret`, or where the last input left it) and the current query.
    pub fn current_match(&self, caret: Option<usize>) -> Option<Match> {
        let level = self.level.as_ref()?;
        Some(Match {
            end: caret.unwrap_or(level.matched.end),
            query: self.query.clone(),
            ..level.matched.clone()
        })
    }

    /// Where the list is placed. That is the trigger's start, or the current argument's start, or
    /// where a level after [`After::Continue`] starts. It stays there as the query grows.
    pub fn anchor(&self) -> Option<usize> {
        let level = self.level.as_ref()?;
        Some(match level.follows_caret() {
            true => level.query_start,
            false => level.matched.start,
        })
    }

    /// The rows the list shows for the current level, in order. Empty with no match.
    pub fn rows(&self) -> impl Iterator<Item = Row<'_, K>> {
        let entries = self.entries();
        let highlighted = self.highlighted();
        (0..self.listing.rows.len()).filter_map(move |index| {
            let path = *self
                .listing
                .paths
                .get(self.listing.rows.source_index(index))?;
            Some(match path {
                Path::Item(entry, child) => {
                    let item = match (entries.get(entry)?, child) {
                        (Entry::Item(item), None) => item,
                        (Entry::Group { items, .. }, Some(child)) => items.get(child)?,
                        _ => return None,
                    };
                    Row::Item {
                        item,
                        highlighted: highlighted == Some(&item.key),
                        matched: self.listing.rows.matched(index),
                    }
                }
                Path::Group(entry) => match entries.get(entry)? {
                    Entry::Group { label, .. } => Row::Group(label),
                    _ => return None,
                },
                Path::Separator => Row::Separator,
            })
        })
    }

    /// The highlighted item's key while the list is open.
    pub fn highlighted(&self) -> Option<&K> {
        self.highlighted.as_ref().filter(|_| self.open)
    }

    /// The item a reader hears as active, the field's active descendant. It is the highlighted item
    /// once an arrow moved the highlight since the last edit. A highlight `auto_highlight` or
    /// the pointer set is not heard.
    pub fn active_descendant(&self) -> Option<&K> {
        self.highlighted().filter(|_| self.navigated)
    }

    /// When the host must send [`Input::Tick`], for a loader's pause that ends or a status to say.
    pub fn next_wake(&self) -> Option<f64> {
        let status = self.due.as_ref().map(|(_, at)| *at);
        match (self.loader.next_wake(), status) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// One input, with the field as it is now and the clock's `now` in seconds.
    pub fn apply(&mut self, field: Field<'_>, now: f64, input: Input<'_, K>) -> Outcome<K> {
        let field = Field {
            caret: field
                .caret
                .filter(|&at| at <= field.text.len() && field.text.is_char_boundary(at)),
            ..field
        };
        let revision = self.revision;
        let flipped = self.flipped.take();
        let mut step = Step {
            field,
            now,
            out: Outcome::default(),
            opened: None,
            may_open: true,
        };
        match &input {
            Input::Selected(_) => {}
            Input::Edited {
                edit,
                by: Author::App,
            } if self.pending.is_some() => {
                self.edited_while_selecting(edit);
                return step.out;
            }
            _ => self.pending = None,
        }
        let was_open = self.open;
        let refusal = matches!(input, Input::Refused);
        match input {
            Input::Edited { edit, by } => self.edited(&mut step, edit, by),
            Input::CaretMoved => self.caret_moved(&mut step),
            Input::Key(press) => self.key(&mut step, &press),
            Input::Shortcut => {
                if !field.composing && self.reopen(&mut step, OpenReason::Shortcut, None) {
                    step.out.handled = true;
                }
            }
            Input::Dismiss {
                reason,
                dismissible,
            } => self.dismiss(&mut step, reason, dismissible),
            Input::Hover(key) => {
                if self.open && self.option_index(&key).is_some() {
                    self.set_highlight(Some(key));
                }
            }
            Input::Press(key) => {
                if self.open && self.option_index(&key).is_some() {
                    self.choose(&mut step, &key, false);
                }
            }
            Input::Selected(insertion) => self.selected(&mut step, insertion),
            Input::Refused => {
                if let Some(flip) = flipped {
                    self.refused(&mut step, flip);
                }
            }
            Input::Open { trigger } => self.controller_open(&mut step, trigger),
            Input::SetOpen(false) | Input::Close => {
                self.end(&mut step, OpenReason::Imperative, false)
            }
            Input::SetOpen(true) => match self.level.is_some() {
                true => self.show(&mut step, OpenReason::Imperative),
                false => {
                    self.reopen(&mut step, OpenReason::Imperative, None);
                }
            },
            Input::Insert(text) => self.insert(&mut step, text),
            Input::Loaded { id, result } => self.loaded(&mut step, id, result),
            Input::Tick => self.tick(&mut step),
        }
        if self.open != was_open && !refusal {
            let reason = step.opened.unwrap_or(OpenReason::Imperative);
            step.out.open = Some(OpenChange {
                open: self.open,
                reason,
                trigger: self.trigger().map(str::to_owned),
            });
        }
        step.out.changed |= self.revision != revision;
        step.out
    }

    fn edited(&mut self, step: &mut Step<'_, K>, edit: Edit, by: Author) {
        self.move_dismissed(&edit);
        let user = by == Author::User;
        step.may_open = user;
        self.app_edited = !user;
        let current = (self.level.as_ref()).map(|l| (l.matched.start, l.matched.trigger.clone()));
        let kept = self.map_level(&edit);
        if step.field.composing {
            if !kept {
                self.end(step, OpenReason::InputChange, false);
            }
            return;
        }
        if self.level.as_ref().is_some_and(Level::follows_caret) {
            return self.follow_level(step, &edit, kept, user);
        }
        let found = self.match_at_caret(step.field, None);
        let Some(found) = found else {
            if current.is_some() {
                self.end(step, OpenReason::InputChange, false);
            }
            return;
        };
        let m = &found.matched;
        let dismissed =
            (self.dismissed.iter()).any(|d| d.start == m.start && d.trigger == m.trigger);
        let edit_end = edit.range.start + edit.inserted;
        let touched = edit.range.start <= m.end && edit_end >= m.start;
        let same = (current.as_ref())
            .is_some_and(|(start, trigger)| *start == m.start && *trigger == m.trigger);
        if dismissed || (!same && !(user && touched)) {
            if current.is_some() {
                self.end(step, OpenReason::InputChange, false);
            }
            return;
        }
        let query = found.matched.query.clone();
        let reason = OpenReason::InputChange;
        self.enter(
            step,
            Level::from_found(found),
            query,
            QueryReason::InputChange,
            reason,
        );
    }

    /// Moves the current level's offsets along with `edit`. Returns `false`, and moves nothing,
    /// when the edit reached into the text from the match's start to the current query's start,
    /// or, for a level that continues, into the item inserted before it.
    fn map_level(&mut self, edit: &Edit) -> bool {
        let Some(level) = self.level.as_mut() else {
            return true;
        };
        let range = &edit.range;
        if range.start >= level.query_start {
            level.matched.end = moved_by(level.matched.end, edit);
            return true;
        }
        let start = level.matched.start;
        if range.end > start || (level.continued && range.end == start) {
            return false;
        }
        let shift = |at: &mut usize| *at = *at - (range.end - range.start) + edit.inserted;
        shift(&mut level.matched.start);
        shift(&mut level.matched.end);
        shift(&mut level.trigger_end);
        shift(&mut level.query_start);
        level.starts.iter_mut().for_each(shift);
        if let Some(shown) = self.shown.as_mut() {
            shift(&mut shown.query_start);
        }
        true
    }

    fn follow_level(&mut self, step: &mut Step<'_, K>, edit: &Edit, kept: bool, user: bool) {
        let Some(level) = self.level.as_ref() else {
            return;
        };
        let Some(at) = step.field.caret else {
            return self.end(step, OpenReason::InputChange, false);
        };
        if !kept || at < level.query_start {
            return match user {
                true => self.step_back(step, edit.range.start.min(at)),
                false => self.end(step, OpenReason::InputChange, false),
            };
        }
        let query = text_from(step.field, level.query_start).unwrap_or("");
        let rule = &self.triggers[level.rule];
        if query.contains('\n') || (level.continued && !valid_query(query, rule)) {
            return self.end(step, OpenReason::InputChange, false);
        }
        let query = query.to_owned();
        let mut level = level.clone();
        level.matched.end = at;
        let reason = OpenReason::InputChange;
        self.enter(step, level, query, QueryReason::InputChange, reason);
    }

    /// Goes back to the argument whose start is at or before `keep`, or to the match at the
    /// caret once no argument start is. A level that continues ends once the caret is before
    /// it.
    fn step_back(&mut self, step: &mut Step<'_, K>, keep: usize) {
        let (Some(mut level), Some(at)) = (self.level.clone(), step.field.caret) else {
            return;
        };
        if level.continued && at < level.query_start {
            return self.end(step, OpenReason::InputChange, false);
        }
        while level.starts.last().is_some_and(|&start| start > keep) {
            level.starts.pop();
            if let Some(argument) = level.argument() {
                let name = argument.name.clone();
                level.values.retain(|(held, _)| *held != name);
            }
        }
        if let Some(&start) = level.starts.last() {
            level.query_start = start;
            level.matched.end = at;
            let query = text_from(step.field, start).unwrap_or("").to_owned();
            let reason = OpenReason::InputChange;
            return self.enter(step, level, query, QueryReason::InputChange, reason);
        }
        self.level = None;
        match self.match_at_caret(step.field, None) {
            Some(found) => {
                let query = found.matched.query.clone();
                let reason = OpenReason::InputChange;
                self.enter(
                    step,
                    Level::from_found(found),
                    query,
                    QueryReason::InputChange,
                    reason,
                );
            }
            None => self.end(step, OpenReason::InputChange, false),
        }
    }

    fn caret_moved(&mut self, step: &mut Step<'_, K>) {
        let Some(level) = self.level.as_ref() else {
            return;
        };
        let inside = step.field.caret.is_some_and(|at| at >= level.query_start);
        if !inside {
            return self.end(step, OpenReason::CaretMove, false);
        }
        if level.follows_caret() {
            return;
        }
        let start = level.matched.start;
        let found = self.match_at_caret(step.field, None);
        if found.map(|found| found.matched.start) != Some(start) {
            self.end(step, OpenReason::CaretMove, false);
        }
    }

    fn key(&mut self, step: &mut Step<'_, K>, press: &KeyPress<'_>) {
        if step.field.composing {
            return;
        }
        let Some(level) = self.level.as_ref() else {
            return;
        };
        let in_arguments = level.item.is_some();
        let Mods {
            shift,
            primary,
            alt,
            secondary,
        } = press.mods;
        let modified = shift || primary || alt || secondary;
        let moved = match press.key {
            KeyName::Down if !(alt || primary) => Some(1),
            KeyName::Up if !(alt || primary) => Some(-1),
            KeyName::PageDown => Some(PAGE as isize),
            KeyName::PageUp => Some(-(PAGE as isize)),
            _ => None,
        };
        if let Some(moved) = moved {
            if self.open {
                step.out.handled = true;
                self.navigated = true;
                self.revision += 1;
                self.move_highlight(moved);
            }
            return;
        }
        match press.key {
            // An app's ⌘Enter or Control+Enter, such as a submit, waits until the list closes.
            KeyName::Enter if self.open && (primary || secondary) && !(shift || alt) => {
                step.out.handled = true;
            }
            KeyName::Enter if !modified && (self.open || in_arguments) => {
                step.out.handled = true;
                if in_arguments {
                    self.accept(step, None, false);
                } else if let Some(key) = self.highlighted.clone() {
                    self.choose(step, &key, false);
                }
            }
            KeyName::Tab if !modified => {
                if in_arguments {
                    step.out.handled = true;
                    self.accept(step, None, true);
                } else if let Some(key) = self.highlighted().cloned() {
                    step.out.handled = true;
                    self.choose(step, &key, true);
                }
            }
            KeyName::Escape if !self.open => {
                step.out.handled = true;
                self.end(step, OpenReason::EscapeKey, true);
            }
            KeyName::Home | KeyName::End => self.end(step, OpenReason::CaretMove, false),
            _ => {}
        }
    }

    fn dismiss(&mut self, step: &mut Step<'_, K>, reason: Dismissal, dismissible: bool) {
        if !self.open {
            return;
        }
        step.out.handled = true;
        if !dismissible {
            if matches!(reason, Dismissal::EscapeKey | Dismissal::OutsidePress) {
                step.out.refused = Some(reason);
            }
            return;
        }
        self.end(step, reason.into(), reason == Dismissal::EscapeKey);
    }

    fn choose(&mut self, step: &mut Step<'_, K>, key: &K, tab: bool) {
        let Some(level) = self.level.as_ref() else {
            return;
        };
        if level.item.is_some() {
            return self.accept(step, Some(key), tab);
        }
        let (Some(item), Some(at)) = (self.item_for(key).cloned(), step.field.caret) else {
            return;
        };
        if item.disabled || at < level.query_start {
            return;
        }
        if item.arguments.is_empty() {
            let level = level.clone();
            return self.complete(step, &item, &level, at, tab);
        }
        let text = format!("{}{} ", level.matched.trigger, item.label);
        let mut level = level.clone();
        self.write(step, level.matched.start..at, text.clone());
        let start = level.matched.start + text.len();
        level.item = Some(item);
        level.starts = vec![start];
        level.values = Vec::new();
        level.query_start = start;
        level.matched.end = start;
        let reason = OpenReason::ItemPress;
        self.enter(step, level, String::new(), QueryReason::ItemPress, reason);
    }

    /// Accepts the current argument's value: `pressed`, else the highlighted suggestion, else
    /// the typed text.
    fn accept(&mut self, step: &mut Step<'_, K>, pressed: Option<&K>, tab: bool) {
        let Some(level) = self.level.clone() else {
            return;
        };
        let (Some(argument), Some(at)) = (level.argument(), step.field.caret) else {
            return;
        };
        let Some(typed) = text_from(step.field, level.query_start) else {
            return;
        };
        let query = async_options::javascript_trim(typed).to_owned();
        let chosen = match pressed {
            Some(key) => match self.option_index(key) {
                Some(_) => self.item_for(key).cloned(),
                None => return,
            },
            None => (self.highlighted())
                .and_then(|key| self.item_for(key))
                .cloned(),
        };
        if chosen.as_ref().is_some_and(|item| item.disabled) {
            return;
        }
        let value = match &chosen {
            Some(item) => item.key.to_string(),
            None if argument.allow_custom_value => query.clone(),
            None => String::new(),
        };
        if value.is_empty() && argument.required {
            return;
        }
        let mut level = level.clone();
        if !value.is_empty() {
            let name = &argument.name;
            match level.values.iter_mut().find(|(held, _)| held == name) {
                Some(held) => held.1 = value,
                None => level.values.push((name.clone(), value)),
            }
        }
        let label = chosen.map_or(query, |item| item.label);
        let item = level.item.clone().expect("an argument level has its item");
        let rest = &item.arguments[level.starts.len()..];
        let finish = rest.is_empty() || (!tab && rest.iter().all(|next| !next.required));
        let text = match label.is_empty() {
            true => String::new(),
            false => format!("{label} "),
        };
        if !text.is_empty() {
            self.write(step, level.query_start..at, text.clone());
        }
        let next = level.query_start + text.len();
        if finish {
            return self.complete(step, &item, &level, next, tab);
        }
        level.starts.push(next);
        level.query_start = next;
        level.matched.end = next;
        let reason = OpenReason::ItemPress;
        self.enter(step, level, String::new(), QueryReason::ItemPress, reason);
    }

    fn complete(
        &mut self,
        step: &mut Step<'_, K>,
        item: &Item<K>,
        level: &Level<K>,
        at: usize,
        tab: bool,
    ) {
        let rule = &self.triggers[level.rule];
        let range = level.matched.start..at;
        let query = match level.continued {
            true => text_from(step.field, level.query_start)
                .unwrap_or("")
                .to_owned(),
            false => level.matched.query.clone(),
        };
        let matched = Match {
            end: at,
            query,
            ..level.matched.clone()
        };
        let text = match rule.insert {
            Some(insert) => insert(item, &matched, &level.values),
            None => {
                let trigger = if level.continued {
                    ""
                } else {
                    &level.matched.trigger
                };
                let first = format!("{trigger}{}", item.label);
                let values = level.values.iter().map(|(_, value)| value.as_str());
                let words: Vec<&str> = std::iter::once(first.as_str()).chain(values).collect();
                format!("{} ", words.join(" "))
            }
        };
        self.pending = Some(Pending {
            rule: level.rule,
            trigger: level.matched.trigger.clone(),
            range: Some(range.clone()),
            text: text.clone(),
            after: item.after,
            tab,
            at,
        });
        step.out.selection = Some(Selection {
            key: item.key.clone(),
            label: item.label.clone(),
            matched,
            arguments: level.values.clone(),
            range,
            text,
            after: item.after,
            tab,
        });
    }

    /// The app's edit while it answers a selection, as `onSelect` runs. The choice's range moves
    /// with an edit wholly before or after it, and an edit that reaches into it drops the
    /// choice's write, so the app's text stands. An edit that changes no text changes nothing.
    fn edited_while_selecting(&mut self, edit: &Edit) {
        if edit.range.is_empty() && edit.inserted == 0 {
            return;
        }
        self.app_edited = true;
        self.move_dismissed(edit);
        self.map_level(edit);
        let Some(pending) = self.pending.as_mut() else {
            return;
        };
        pending.at = moved_by(pending.at, edit);
        pending.range = pending.range.take().and_then(|range| match &edit.range {
            at if at.end <= range.start => {
                Some(moved_by(range.start, edit)..moved_by(range.end, edit))
            }
            at if at.start >= range.end => Some(range),
            _ => None,
        });
    }

    fn selected(&mut self, step: &mut Step<'_, K>, insertion: Insertion) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        let written = match insertion {
            Insertion::Default => Some(pending.text.clone()),
            Insertion::Text(text) => Some(text),
            Insertion::Nothing => None,
        };
        let written = pending.range.clone().zip(written);
        let caret = match &written {
            Some((range, text)) => range.start + text.len(),
            None => step.field.caret.unwrap_or(pending.at),
        };
        if let Some((range, text)) = written {
            self.write(step, range, text);
        }
        if pending.after == After::Continue {
            let level = Level {
                rule: pending.rule,
                matched: Match {
                    trigger: pending.trigger,
                    start: caret,
                    end: caret,
                    query: String::new(),
                },
                trigger_end: caret,
                query_start: caret,
                item: None,
                starts: Vec::new(),
                values: Vec::new(),
                continued: true,
            };
            let reason = OpenReason::ItemPress;
            return self.enter(step, level, String::new(), QueryReason::ItemPress, reason);
        }
        self.end(step, OpenReason::ItemPress, false);
        step.out.submit = pending.after == After::Submit && !pending.tab;
    }

    fn refused(&mut self, step: &mut Step<'_, K>, flip: Flip<K>) {
        let restores = matches!(
            flip.reason,
            OpenReason::EscapeKey
                | OpenReason::OutsidePress
                | OpenReason::FocusOut
                | OpenReason::WindowBlur
                | OpenReason::Imperative
        );
        if let Some(ended) = flip.ended.filter(|_| restores) {
            let ended = *ended;
            self.dismissed.truncate(ended.dismissed);
            self.level = Some(ended.level);
            self.shown = ended.shown;
            self.query = ended.query;
            self.hint = ended.hint;
            self.listing = ended.listing;
            self.loader = ended.loader;
            self.loading = ended.loading;
            if self.loading == Status::Loading {
                self.load_level(step, false);
            }
        }
        self.open = flip.was_open && self.lists();
        let listed = |key: &K| self.open && self.option_index(key).is_some();
        self.highlighted = flip.highlighted.filter(listed);
        self.navigated = flip.navigated && self.highlighted.is_some();
        self.revision += 1;
        self.announce(step);
    }

    fn controller_open(&mut self, step: &mut Step<'_, K>, trigger: Option<&str>) {
        let first = self.triggers.first().map(|first| first.text.as_str());
        let Some(text) = trigger.or(first).map(str::to_owned) else {
            return;
        };
        let Some(at) = step.field.caret else {
            return;
        };
        let here = self.match_at_caret(step.field, None);
        let typed = here.is_none_or(|found| found.matched.trigger != text);
        if typed {
            self.write(step, at..at, text.clone());
        }
        let pending_insertion = typed.then_some(text.as_str());
        self.reopen(step, OpenReason::Imperative, pending_insertion);
    }

    fn insert(&mut self, step: &mut Step<'_, K>, text: &str) {
        let Some(at) = step.field.caret else {
            return;
        };
        let start = (self.level.as_ref()).map_or(at, |level| level.matched.start.min(at));
        self.write(step, start..at, text.to_owned());
        if self.level.is_some() {
            self.end(step, OpenReason::ItemPress, false);
        }
    }

    fn loaded(&mut self, step: &mut Step<'_, K>, id: RequestId, result: Result<Vec<Entry<K>>, ()>) {
        let page = result.map(|items| Page {
            items,
            has_more: false,
        });
        if !self.loader.finish(id, page) || !self.loads() {
            return;
        }
        self.loading = self.loader.status();
        step.may_open = !self.app_edited;
        self.settle(step, OpenReason::InputChange);
    }

    fn tick(&mut self, step: &mut Step<'_, K>) {
        let started = self.loader.tick(step.now);
        step.out.abort = step.out.abort.or(started.abort);
        if let (Some(request), Some(level)) = (started.start, self.level.as_ref()) {
            step.out.load = Some(Load {
                request,
                trigger: level.rule,
                argument: level.argument().map(|argument| argument.name.clone()),
            });
        }
        if let Some((message, at)) = self.due.take() {
            if step.now < at - 1e-6 {
                self.due = Some((message, at));
                return;
            }
            let again =
                message != Message::Silent && self.said.message == message && !self.said.again;
            self.said = Said { message, again };
            self.revision += 1;
        }
    }

    fn reopen(
        &mut self,
        step: &mut Step<'_, K>,
        reason: OpenReason,
        pending_insertion: Option<&str>,
    ) -> bool {
        let Some(found) = self.match_at_caret(step.field, pending_insertion) else {
            return false;
        };
        self.dismissed.retain(|d| d.start != found.matched.start);
        let query = found.matched.query.clone();
        let by = match reason {
            OpenReason::Shortcut => QueryReason::InputChange,
            _ => QueryReason::Imperative,
        };
        self.enter(step, Level::from_found(found), query, by, reason);
        true
    }

    fn enter(
        &mut self,
        step: &mut Step<'_, K>,
        level: Level<K>,
        query: String,
        by: QueryReason,
        reason: OpenReason,
    ) {
        let id = LevelId {
            rule: level.rule,
            item: level.item.as_ref().map(|item| item.key.clone()),
            arguments: level.starts.len(),
            query_start: level.query_start,
        };
        let changed_level = self.shown.as_ref() != Some(&id);
        self.shown = Some(id);
        self.hint = hint_for(&level, &query);
        self.navigated = false;
        self.level = Some(level);
        self.revision += 1;
        if self.query != query {
            self.query = query;
            let level = self.level.as_ref().expect("just entered");
            step.out.query = Some(QueryChange {
                query: self.query.clone(),
                reason: by,
                trigger: level.matched.trigger.clone(),
                argument: level.argument().map(|argument| argument.name.clone()),
            });
        }
        if changed_level || self.loads() {
            self.load_level(step, changed_level);
        }
        self.settle(step, reason);
    }

    fn load_level(&mut self, step: &mut Step<'_, K>, changed_level: bool) {
        if !self.loads() {
            step.out.abort = step.out.abort.or(self.loader.cancel().abort);
            self.loading = Status::Idle;
            return;
        }
        if changed_level {
            step.out.abort = step.out.abort.or(self.loader.cancel().abort);
            self.loader = new_loader();
        }
        self.loading = Status::Loading;
        let typed = self.loader.set_query(&self.query, false, step.now);
        step.out.abort = step.out.abort.or(typed.abort);
    }

    fn end(&mut self, step: &mut Step<'_, K>, reason: OpenReason, dismiss: bool) {
        let dismissed = self.dismissed.len();
        if dismiss && let Some(level) = self.level.as_ref().filter(|level| !level.continued) {
            self.dismissed.push(Dismissed {
                trigger: level.matched.trigger.clone(),
                start: level.matched.start,
                trigger_end: level.trigger_end,
            });
        }
        step.out.abort = step.out.abort.or(self.loader.cancel().abort);
        let ended = self.level.take().map(|level| Ended {
            level,
            shown: self.shown.take(),
            query: std::mem::take(&mut self.query),
            hint: std::mem::take(&mut self.hint),
            listing: std::mem::replace(&mut self.listing, Self::no_listing()),
            loader: std::mem::replace(&mut self.loader, new_loader()),
            loading: self.loading,
            dismissed,
        });
        self.shown = None;
        let flips = self.open && step.opened.is_none();
        self.hide(step, reason);
        if let (true, Some(flip)) = (flips, self.flipped.as_mut()) {
            flip.ended = ended.map(Box::new);
        }
        self.hint.clear();
        self.query.clear();
        self.navigated = false;
        self.loading = Status::Idle;
        self.revision += 1;
        self.relist();
        self.announce(step);
    }

    fn settle(&mut self, step: &mut Step<'_, K>, reason: OpenReason) {
        self.relist();
        match self.visible() {
            true => self.show(step, reason),
            false => self.hide(step, reason),
        }
        self.settle_highlight();
        self.announce(step);
    }

    /// Whether the current level lists suggestions. A free-text argument lists none.
    fn lists(&self) -> bool {
        let Some(level) = self.level.as_ref() else {
            return false;
        };
        level.item.is_none() || level.argument().is_some_and(|a| a.items.is_some())
    }

    fn visible(&self) -> bool {
        self.lists()
            && (self.option_count() > 0
                || self.loading == Status::Loading
                || self.config.empty_part)
    }

    fn show(&mut self, step: &mut Step<'_, K>, reason: OpenReason) {
        if !self.open && step.may_open {
            self.flip(step, reason);
            self.open = true;
            self.app_edited = false;
            step.opened = Some(reason);
            self.revision += 1;
        }
    }

    fn hide(&mut self, step: &mut Step<'_, K>, reason: OpenReason) {
        if self.open {
            self.flip(step, reason);
            self.open = false;
            self.highlighted = None;
            self.navigated = false;
            step.opened = Some(reason);
            self.revision += 1;
        }
    }

    fn flip(&mut self, step: &Step<'_, K>, reason: OpenReason) {
        if step.opened.is_none() {
            self.flipped = Some(Flip {
                was_open: self.open,
                reason,
                highlighted: self.highlighted.clone(),
                navigated: self.navigated,
                ended: None,
            });
        }
    }

    fn settle_highlight(&mut self) {
        let present = self
            .highlighted
            .as_ref()
            .is_some_and(|key| self.option_index(key).is_some());
        let first = self.first_option();
        if self.config.auto_highlight && first.is_some() {
            if present && self.navigated {
                return;
            }
            return self.set_highlight(first);
        }
        if self.highlighted.is_some() && !present {
            self.set_highlight(None);
        }
    }

    fn first_option(&self) -> Option<K> {
        let rows = &self.listing.rows;
        let options = (0..rows.len()).filter(|&index| rows.row_kind(index) == RowKind::Choice);
        let enabled = options.clone().find(|&index| !rows.disabled(index));
        match rows.key(enabled.or_else(|| options.clone().next())?) {
            RowKey::Item(key) => Some(key.clone()),
            _ => None,
        }
    }

    fn set_highlight(&mut self, key: Option<K>) {
        if self.highlighted != key {
            self.highlighted = key;
            self.revision += 1;
        }
    }

    fn move_highlight(&mut self, step: isize) {
        let rows = &self.listing.rows;
        let keys: Vec<&K> = (0..rows.len())
            .filter_map(|index| match rows.key(index) {
                RowKey::Item(key) => Some(key),
                _ => None,
            })
            .collect();
        let count = keys.len();
        if count == 0 {
            return;
        }
        let current = self
            .highlighted
            .as_ref()
            .and_then(|key| keys.iter().position(|k| *k == key));
        let index = match current {
            None => match step > 0 {
                true => 0,
                false => count - 1,
            },
            Some(index) => {
                let next = index as isize + step;
                match self.config.looping && step.abs() == 1 {
                    true => next.rem_euclid(count as isize) as usize,
                    false => next.clamp(0, count as isize - 1) as usize,
                }
            }
        };
        let key = keys[index].clone();
        self.set_highlight(Some(key));
    }

    fn option_index(&self, key: &K) -> Option<usize> {
        self.listing.rows.index_of(&RowKey::Item(key.clone()))
    }

    fn option_count(&self) -> usize {
        let rows = &self.listing.rows;
        (0..rows.len())
            .filter(|&index| rows.row_kind(index) == RowKind::Choice)
            .count()
    }

    fn announce(&mut self, step: &Step<'_, K>) {
        let message = self.message();
        self.due = Some((message, step.now + STATUS_DELAY));
    }

    fn message(&self) -> Message {
        let Some(level) = self.level.as_ref() else {
            return Message::Silent;
        };
        if self.loading == Status::Loading {
            return Message::Loading;
        }
        if !self.open {
            return match level.argument() {
                Some(argument) => Message::Argument {
                    name: argument.name.clone(),
                    hint: self.hint.clone(),
                },
                None => Message::Silent,
            };
        }
        match self.option_count() {
            0 => Message::NoMatches,
            count => Message::Suggestions {
                count,
                tab_for_next: level.item.is_some(),
            },
        }
    }

    fn write(&mut self, step: &mut Step<'_, K>, range: Range<usize>, text: String) {
        self.move_dismissed(&Edit {
            range: range.clone(),
            inserted: text.len(),
        });
        step.out.write = Some(Write { range, text });
    }

    fn move_dismissed(&mut self, edit: &Edit) {
        let dismissed = std::mem::take(&mut self.dismissed).into_iter();
        let moved = dismissed.filter_map(|d| map_dismissed(d, &edit.range, edit.inserted));
        self.dismissed = moved.collect();
    }

    fn match_at_caret(&self, field: Field<'_>, pending_insertion: Option<&str>) -> Option<Found> {
        let at = field.caret?;
        let limit = look_behind(&self.triggers);
        let start = window_start(field.text, at, limit);
        let Some(inserted) = pending_insertion else {
            return find_match(&field.text[start..at], start, &self.triggers);
        };
        let before = format!("{}{inserted}", &field.text[start..at]);
        let from = window_start(&before, before.len(), limit);
        find_match(&before[from..], start + from, &self.triggers)
    }

    fn level_items(&self) -> Option<&Items<K>> {
        let level = self.level.as_ref()?;
        match &level.item {
            Some(_) => level.argument()?.items.as_ref(),
            None => Some(&self.triggers.get(level.rule)?.items),
        }
    }

    fn loads(&self) -> bool {
        matches!(self.level_items(), Some(Items::Loader))
    }

    fn entries(&self) -> &[Entry<K>] {
        match self.level_items() {
            Some(Items::Data(entries)) => entries,
            Some(Items::Loader) => self.loader.items(),
            None => &[],
        }
    }

    fn item_for(&self, key: &K) -> Option<&Item<K>> {
        self.entries().iter().find_map(|entry| match entry {
            Entry::Item(item) => (item.key == *key).then_some(item),
            Entry::Group { items, .. } => items.iter().find(|item| item.key == *key),
            Entry::Separator => None,
        })
    }

    fn no_listing() -> Listing<K> {
        Listing {
            rows: combobox::listing(&Flat::new(&[]), 0..0, Filter::Off, "", |_| None),
            paths: Vec::new(),
        }
    }

    fn relist(&mut self) {
        let filter = match (self.loads(), self.level.as_ref()) {
            (false, Some(level)) => self.triggers[level.rule].filter,
            _ => Filter::Off,
        };
        let flat = Flat::new(self.entries());
        let query = self.query.as_str();
        let folded = combobox::fold(query.trim());
        let weight = match filter {
            Filter::Fuzzy => crate::command::KEYWORD_WEIGHT,
            _ => 1.0,
        };
        let score = |index: usize| {
            let FlatRow::Item(item) = &flat.rows[index].0 else {
                return None;
            };
            let label = filter.score(&item.label, query, &folded);
            let words = item
                .keywords
                .iter()
                .filter_map(|word| filter.score(word, query, &folded));
            label
                .into_iter()
                .chain(words.map(|score| score * weight))
                .reduce(f64::max)
        };
        let mut rows = combobox::listing(&flat, 0..flat.len(), filter, query, score);
        let rule = (self.level.as_ref()).and_then(|level| self.triggers.get(level.rule));
        let paths: Vec<Path> = flat.rows.iter().map(|(_, path)| *path).collect();
        if let Some(max_visible) = rule.and_then(|rule| rule.max_visible) {
            cap(&mut rows, &paths, max_visible);
        }
        self.listing = Listing { rows, paths };
    }
}

/// Lists the first `most` items, vercel's `maxVisible`, with the groups and separators between
/// them. A group label stays only above an item of its own, and a separator only between two
/// rows that stay.
fn cap<K: Clone + Eq + Hash + Debug>(
    rows: &mut Presentation<RowKey<K>>,
    paths: &[Path],
    most: usize,
) {
    let kind = |index| rows.row_kind(index);
    let path = |index| paths[rows.source_index(index)];
    let items = (0..rows.len()).filter(|&index| kind(index) == RowKind::Choice);
    let listed: Vec<usize> = items.take(most).collect();
    let groups: Vec<usize> = (listed.iter())
        .filter_map(|&index| match path(index) {
            Path::Item(group, Some(_)) => Some(group),
            _ => None,
        })
        .collect();
    let last = listed.last().copied();
    let mut before = None;
    let kept: Vec<bool> = (0..rows.len())
        .map(|index| {
            let keep = match kind(index) {
                RowKind::Choice => listed.contains(&index),
                RowKind::GroupHeader => {
                    matches!(path(index), Path::Group(group) if groups.contains(&group))
                }
                RowKind::Separator => {
                    before.is_some_and(|kind| kind != RowKind::Separator)
                        && last.is_some_and(|last| index < last)
                }
            };
            if keep {
                before = Some(kind(index));
            }
            keep
        })
        .collect();
    rows.retain(|index| kept[index]);
}

fn new_loader<K>() -> AsyncOptions<Entry<K>, ()> {
    let config = async_options::Config {
        debounce: LOAD_DEBOUNCE,
        min_length: 0,
    };
    AsyncOptions::new("", config)
}

fn text_from<'a>(field: Field<'a>, start: usize) -> Option<&'a str> {
    let at = field.caret?;
    field.text.get(start..at)
}

/// Where offset `at` of the text before `edit` is after it. An offset inside what the edit
/// replaced goes to the end of the inserted text.
fn moved_by(at: usize, edit: &Edit) -> usize {
    let range = &edit.range;
    match at {
        at if at >= range.end => at - (range.end - range.start) + edit.inserted,
        at if at > range.start => range.start + edit.inserted,
        at => at,
    }
}

fn hint_for<K>(level: &Level<K>, query: &str) -> String {
    let (Some(item), Some(index)) = (level.item.as_ref(), level.starts.len().checked_sub(1)) else {
        return String::new();
    };
    let from = if query.is_empty() { index } else { index + 1 };
    let rest = item.arguments.get(from..).unwrap_or(&[]);
    let hints: Vec<Cow<'_, str>> = rest
        .iter()
        .map(|argument| match &argument.hint {
            Some(hint) => Cow::Borrowed(hint.as_str()),
            None => Cow::Owned(format!("<{}>", argument.name)),
        })
        .collect();
    hints.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    type Key = &'static str;

    fn item(key: Key, label: &str) -> Item<Key> {
        Item::new(key, label)
    }

    fn people() -> Items<Key> {
        let dan = Item {
            disabled: true,
            ..item("dan", "Dan")
        };
        let names = [
            ("alice", "Alice"),
            ("alan", "Alan"),
            ("bob", "Bob"),
            ("carol", "Carol"),
        ];
        let mut entries: Vec<Entry<Key>> = names.map(|(key, label)| item(key, label).into()).into();
        entries.push(dan.into());
        Items::Data(entries)
    }

    fn choices(keys: &[Key]) -> Option<Items<Key>> {
        Some(Items::Data(
            keys.iter().map(|&key| item(key, key).into()).collect(),
        ))
    }

    fn commands() -> Items<Key> {
        let model = Argument {
            required: true,
            items: choices(&["opus", "sonnet", "haiku"]),
            ..Argument::new("model")
        };
        let effort = Argument {
            items: choices(&["low", "medium", "high"]),
            ..Argument::new("effort")
        };
        let entries = vec![
            Item {
                arguments: vec![model, effort],
                ..item("model", "model")
            },
            Item {
                arguments: vec![Argument::new("query")],
                ..item("search", "search")
            },
            Item {
                after: After::Submit,
                ..item("send", "send")
            },
        ];
        Items::Data(entries.into_iter().map(Entry::from).collect())
    }

    fn tags() -> Items<Key> {
        let entries = [("design", "design"), ("dev", "dev")].map(|(key, label)| Item {
            after: After::Continue,
            ..item(key, label)
        });
        Items::Data(entries.into_iter().map(Entry::from).collect())
    }

    fn triggers() -> Vec<Trigger<Key>> {
        vec![
            Trigger::new("@", people()),
            Trigger {
                boundary: Boundary::Start,
                ..Trigger::new("/", commands())
            },
            Trigger::new("#", Items::Loader),
            Trigger::new("+", tags()),
        ]
    }

    struct Ed {
        menu: TriggerMenu<Key>,
        text: String,
        caret: Option<usize>,
        composing: bool,
        now: f64,
        dismissible: bool,
        refuse_opens: bool,
        refuse_closes: bool,
        answer: Insertion,
        edit_on_select: Option<(Range<usize>, &'static str)>,
        opens: Vec<(bool, OpenReason)>,
        queries: Vec<(String, QueryReason, Option<String>)>,
        selections: Vec<Selection<Key>>,
        loads: Vec<Load>,
        aborts: Vec<RequestId>,
        refused: Vec<Dismissal>,
        submits: usize,
        last: Outcome<Key>,
    }

    impl Ed {
        fn new(config: Config) -> Self {
            Ed::with(triggers(), config)
        }

        fn with(triggers: Vec<Trigger<Key>>, config: Config) -> Self {
            Ed {
                menu: TriggerMenu::new(triggers, config),
                text: String::new(),
                caret: Some(0),
                composing: false,
                now: 0.0,
                dismissible: true,
                refuse_opens: false,
                refuse_closes: false,
                answer: Insertion::Default,
                edit_on_select: None,
                opens: Vec::new(),
                queries: Vec::new(),
                selections: Vec::new(),
                loads: Vec::new(),
                aborts: Vec::new(),
                refused: Vec::new(),
                submits: 0,
                last: Outcome::default(),
            }
        }

        fn send(&mut self, input: Input<'_, Key>) -> &Outcome<Key> {
            let field = Field {
                text: &self.text,
                caret: self.caret,
                composing: self.composing,
            };
            let out = self.menu.apply(field, self.now, input);
            self.last = out.clone();
            if let Some(write) = &out.write {
                self.text.replace_range(write.range.clone(), &write.text);
                self.caret = Some(write.range.start + write.text.len());
            }
            if let Some(change) = &out.open {
                self.opens.push((change.open, change.reason));
            }
            if let Some(change) = &out.query {
                let argument = change.argument.clone();
                self.queries
                    .push((change.query.clone(), change.reason, argument));
            }
            self.loads.extend(out.load.clone());
            self.aborts.extend(out.abort);
            self.refused.extend(out.refused);
            self.submits += usize::from(out.submit);
            let refuse = |change: &OpenChange| match change.open {
                true => self.refuse_opens,
                false => self.refuse_closes,
            };
            if out.open.as_ref().is_some_and(refuse) {
                self.send(Input::Refused);
            }
            if let Some(selection) = out.selection {
                self.selections.push(selection);
                if let Some((range, text)) = self.edit_on_select.take() {
                    self.replace(range, text, Author::App);
                }
                let answer = self.answer.clone();
                self.send(Input::Selected(answer));
                self.last.handled |= out.handled;
            }
            &self.last
        }

        fn type_by(&mut self, text: &str, by: Author) {
            let at = self.caret.expect("a caret to type at");
            self.text.insert_str(at, text);
            self.caret = Some(at + text.len());
            let edit = Edit {
                range: at..at,
                inserted: text.len(),
            };
            self.send(Input::Edited { edit, by });
        }

        fn type_(&mut self, text: &str) {
            self.type_by(text, Author::User);
        }

        fn backspace(&mut self) {
            let at = self.caret.expect("a caret");
            let start = self.text[..at]
                .char_indices()
                .next_back()
                .map_or(0, |(i, _)| i);
            self.text.replace_range(start..at, "");
            self.caret = Some(start);
            let edit = Edit {
                range: start..at,
                inserted: 0,
            };
            self.send(Input::Edited {
                edit,
                by: Author::User,
            });
        }

        fn replace(&mut self, range: Range<usize>, text: &str, by: Author) {
            self.text.replace_range(range.clone(), text);
            self.caret = Some(range.start + text.len());
            let edit = Edit {
                range,
                inserted: text.len(),
            };
            self.send(Input::Edited { edit, by });
        }

        fn offsets_fit(&self) -> bool {
            let fits = |at: usize| self.text.is_char_boundary(at);
            let current = self.menu.current_match(None);
            self.menu.anchor().is_none_or(fits)
                && current.is_none_or(|m| fits(m.start) && fits(m.end) && m.start <= m.end)
        }

        fn move_caret(&mut self, at: usize) {
            self.caret = Some(at);
            self.send(Input::CaretMoved);
        }

        fn press(&mut self, key: KeyName<'static>) -> bool {
            self.press_with(key, Mods::NONE)
        }

        fn press_with(&mut self, key: KeyName<'static>, mods: Mods) -> bool {
            let press = KeyPress {
                key,
                mods,
                repeat: false,
                now: self.now,
            };
            if key == KeyName::Escape && self.menu.is_open() {
                let dismissible = self.dismissible;
                let reason = Dismissal::EscapeKey;
                return self
                    .send(Input::Dismiss {
                        reason,
                        dismissible,
                    })
                    .handled;
            }
            self.send(Input::Key(press)).handled
        }

        fn wait(&mut self, seconds: f64) {
            let until = self.now + seconds;
            while let Some(at) = self.menu.next_wake().filter(|&at| at <= until) {
                self.now = self.now.max(at);
                self.send(Input::Tick);
            }
            self.now = until;
        }

        fn labels(&self) -> Vec<String> {
            let rows = self.menu.rows();
            let labels = rows.map(|row| match row {
                Row::Item { item, .. } => item.label.clone(),
                Row::Group(label) => format!("[{label}]"),
                Row::Separator => "---".into(),
            });
            labels.collect()
        }

        fn said(&self) -> String {
            self.menu.said().to_string()
        }
    }

    fn ed() -> Ed {
        Ed::new(Config::default())
    }

    #[test]
    fn typing_a_trigger_opens_the_menu_and_the_query_filters_it() {
        let mut ed = ed();
        ed.type_("hi @");
        assert!(ed.menu.is_open());
        assert_eq!(ed.opens, [(true, OpenReason::InputChange)]);
        assert_eq!(ed.labels(), ["Alice", "Alan", "Bob", "Carol", "Dan"]);
        ed.type_("al");
        assert_eq!(ed.menu.query(), "al");
        assert_eq!(ed.labels(), ["Alice", "Alan"]);
        assert_eq!(ed.menu.anchor(), Some(3));
    }

    #[test]
    fn an_edit_that_isnt_the_users_never_opens_the_menu() {
        let mut ed = ed();
        ed.type_by("@al", Author::App);
        assert!(!ed.menu.is_open());
        assert_eq!(ed.menu.trigger(), None);
    }

    #[test]
    fn a_caret_move_into_a_match_doesnt_open_it_and_one_out_of_it_closes() {
        let mut ed = ed();
        ed.type_("@al x");
        assert!(!ed.menu.is_open());
        ed.move_caret(3);
        assert!(!ed.menu.is_open());
        ed.move_caret(5);
        ed.type_(" @");
        assert!(ed.menu.is_open());
        ed.move_caret(1);
        assert!(!ed.menu.is_open());
        assert_eq!(ed.opens.last(), Some(&(false, OpenReason::CaretMove)));
    }

    #[test]
    fn closing_empties_the_query_and_reports_only_the_queries_typed_while_open() {
        let mut ed = ed();
        ed.type_("@al");
        assert_eq!(ed.queries, [("al".into(), QueryReason::InputChange, None)]);
        ed.move_caret(0);
        assert!(!ed.menu.is_open());
        assert_eq!(ed.menu.query(), "");
        assert_eq!(ed.queries.len(), 1);
    }

    #[test]
    fn a_query_that_stops_matching_closes_the_menu_and_backspace_reopens_it() {
        let mut ed = ed();
        ed.type_("@alx");
        assert!(!ed.menu.is_open());
        ed.backspace();
        assert!(ed.menu.is_open());
        assert_eq!(ed.labels(), ["Alice", "Alan"]);
    }

    #[test]
    fn choosing_replaces_the_trigger_and_the_query_and_reports_the_value() {
        let mut ed = ed();
        ed.type_("hi @bo");
        ed.send(Input::Press("bob"));
        assert_eq!(ed.text, "hi @Bob ");
        assert_eq!(ed.caret, Some(8));
        let selection = &ed.selections[0];
        assert_eq!(
            (selection.key, selection.matched.trigger.as_str()),
            ("bob", "@")
        );
        assert_eq!(selection.matched.query, "bo");
        assert!(selection.arguments.is_empty());
        assert_eq!(ed.opens.last(), Some(&(false, OpenReason::ItemPress)));
    }

    #[test]
    fn prevent_default_skips_the_insertion_and_insert_writes_the_apps_text() {
        let mut ed = ed();
        ed.answer = Insertion::Nothing;
        ed.type_("@bo");
        ed.send(Input::Press("bob"));
        assert_eq!(ed.text, "@bo");
        assert!(!ed.menu.is_open());
        let mut ed = Ed {
            answer: Insertion::Text("[Bob](/u/bob)".into()),
            ..Ed::new(Config::default())
        };
        ed.type_("@bo");
        ed.press(KeyName::Enter);
        assert_eq!(ed.text, "[Bob](/u/bob)");
    }

    #[test]
    fn set_open_true_reopens_the_match_close_closed_and_needs_a_match() {
        let mut ed = ed();
        ed.type_("hi @al");
        ed.send(Input::Close);
        assert!(!ed.menu.is_open());
        assert_eq!(ed.opens.last(), Some(&(false, OpenReason::Imperative)));
        ed.send(Input::SetOpen(true));
        assert!(ed.menu.is_open());
        assert_eq!(ed.menu.query(), "al");
        let mut ed = Ed::new(Config::default());
        ed.type_("hi");
        ed.send(Input::SetOpen(true));
        assert!(!ed.menu.is_open());
    }

    fn capped(trigger: &str, items: Items<Key>, max_visible: Option<usize>) -> Ed {
        let trigger = Trigger {
            max_visible,
            ..Trigger::new(trigger, items)
        };
        Ed::with(vec![trigger], Config::default())
    }

    #[test]
    fn max_visible_lists_the_first_items_the_query_keeps_and_the_status_counts_those() {
        let mut ed = capped("@", people(), Some(2));
        ed.type_("@");
        assert_eq!(ed.labels(), ["Alice", "Alan"]);
        ed.wait(STATUS_DELAY);
        assert!(ed.said().starts_with("2 suggestions."), "{}", ed.said());
        ed.press(KeyName::Down);
        ed.press(KeyName::Down);
        assert_eq!(ed.menu.highlighted(), Some(&"alice"), "Down wraps");
        ed.send(Input::Hover("carol"));
        assert_eq!(
            ed.menu.highlighted(),
            Some(&"alice"),
            "Carol is past the cap"
        );
        ed.type_("b");
        assert_eq!(ed.labels(), ["Bob"], "the query narrows every item");
        ed.press(KeyName::Enter);
        assert_eq!(ed.text, "@Bob ");
    }

    #[test]
    fn max_visible_keeps_the_groups_and_separators_before_the_last_item() {
        let group = |label: &str, items: &[(Key, &str)]| Entry::Group {
            label: label.into(),
            items: items.iter().map(|&(key, label)| item(key, label)).collect(),
        };
        let cases: [(Option<usize>, &[&str]); 6] = [
            (Some(0), &[]),
            (Some(1), &["[Team]", "Alice"]),
            (Some(2), &["[Team]", "Alice", "Alan"]),
            (Some(3), &["[Team]", "Alice", "Alan", "---", "Bob"]),
            (
                Some(4),
                &["[Team]", "Alice", "Alan", "---", "Bob", "[Guests]", "Carol"],
            ),
            (
                None,
                &[
                    "[Team]", "Alice", "Alan", "---", "Bob", "[Guests]", "Carol", "---",
                ],
            ),
        ];
        for (max_visible, listed) in cases {
            let entries = vec![
                group("Team", &[("alice", "Alice"), ("alan", "Alan")]),
                Entry::Separator,
                item("bob", "Bob").into(),
                group("Guests", &[("carol", "Carol")]),
                Entry::Separator,
            ];
            let mut ed = capped("@", Items::Data(entries), max_visible);
            ed.type_("@");
            assert_eq!(ed.labels(), listed, "{max_visible:?}");
            assert_eq!(ed.menu.is_open(), !listed.is_empty(), "{max_visible:?}");
        }
    }

    #[test]
    fn max_visible_lists_no_group_label_or_separator_without_an_item_beside_it() {
        let empty = || Entry::Group {
            label: "Empty".into(),
            items: Vec::new(),
        };
        let one = |key: Key, label: &str| -> Entry<Key> { item(key, label).into() };
        // The entries, the most the list shows, and the rows it lists.
        type Case = (Vec<Entry<Key>>, usize, &'static [&'static str]);
        let cases: [Case; 3] = [
            (
                vec![
                    one("alice", "Alice"),
                    empty(),
                    one("bob", "Bob"),
                    one("carol", "Carol"),
                ],
                2,
                &["Alice", "Bob"],
            ),
            (vec![one("alice", "Alice"), Entry::Separator], 3, &["Alice"]),
            (
                vec![
                    Entry::Separator,
                    one("alice", "Alice"),
                    Entry::Separator,
                    empty(),
                    Entry::Separator,
                    one("bob", "Bob"),
                ],
                5,
                &["Alice", "---", "Bob"],
            ),
        ];
        for (entries, most, listed) in cases {
            let mut ed = capped("@", Items::Data(entries), Some(most));
            ed.type_("@");
            assert_eq!(ed.labels(), listed, "{listed:?}");
        }
    }

    #[test]
    fn a_press_chooses_only_an_item_the_list_shows() {
        let mut ed = capped("@", people(), Some(1));
        ed.type_("@");
        ed.send(Input::Press("alan"));
        assert!(ed.selections.is_empty(), "Alan is past the cap");
        let mut ed = capped("@", people(), None);
        ed.type_("@b");
        ed.send(Input::Press("alice"));
        assert!(ed.selections.is_empty(), "the query leaves Alice out");
        ed.send(Input::Press("bob"));
        assert_eq!(ed.text, "@Bob ");
    }

    #[test]
    fn max_visible_caps_loaded_items_and_an_arguments_suggestions_too() {
        let mut ed = capped("#", Items::Loader, Some(1));
        ed.type_("#");
        ed.wait(0.2);
        let id = ed.loads[0].request.id;
        let found = ["alpha", "beta"].map(|key| item(key, key).into());
        ed.send(Input::Loaded {
            id,
            result: Ok(found.into()),
        });
        assert_eq!(ed.labels(), ["alpha"]);

        let mut ed = capped("/", commands(), Some(2));
        ed.type_("/mo");
        ed.press(KeyName::Enter);
        assert_eq!(ed.menu.argument(), Some("model"));
        assert_eq!(ed.labels(), ["opus", "sonnet"]);
        ed.type_("h");
        assert_eq!(ed.labels(), ["haiku"]);
    }

    #[test]
    fn a_stale_load_never_lands_and_its_request_aborts() {
        let mut ed = ed();
        ed.type_("#a");
        assert_eq!(ed.menu.loading(), Status::Loading);
        assert!(ed.menu.is_open());
        ed.wait(0.2);
        let first = ed.loads[0].request.clone();
        assert_eq!((first.query.as_str(), ed.loads[0].trigger), ("a", 2));
        ed.type_("l");
        assert_eq!(ed.aborts, [first.id]);
        ed.wait(0.2);
        let second = ed.loads[1].request.clone();
        assert_eq!(second.query, "al");
        let alpha = vec![item("alpha", "alpha").into()];
        ed.send(Input::Loaded {
            id: second.id,
            result: Ok(alpha),
        });
        let stale = vec![item("stale", "stale").into()];
        ed.send(Input::Loaded {
            id: first.id,
            result: Ok(stale),
        });
        assert_eq!(ed.labels(), ["alpha"]);
        assert_eq!(ed.menu.loading(), Status::Idle);
    }

    #[test]
    fn closing_before_a_load_starts_still_lets_the_next_open_load() {
        let mut ed = ed();
        ed.type_("#");
        ed.backspace();
        ed.type_("#");
        ed.wait(0.2);
        let queries: Vec<&str> = ed
            .loads
            .iter()
            .map(|load| load.request.query.as_str())
            .collect();
        assert_eq!(queries, [""]);
        let id = ed.loads[0].request.id;
        let alpha = vec![item("alpha", "alpha").into()];
        ed.send(Input::Loaded {
            id,
            result: Ok(alpha),
        });
        assert_eq!(ed.labels(), ["alpha"]);
        assert!(ed.menu.is_open());
        assert_eq!(ed.menu.loading(), Status::Idle);
    }

    #[test]
    fn a_loader_says_loading_keeps_the_list_open_and_a_failure_keeps_the_items() {
        let mut ed = ed();
        ed.type_("#d");
        ed.wait(0.4);
        assert_eq!(ed.said(), "Loading");
        assert!(ed.menu.is_open());
        let id = ed.loads[0].request.id;
        ed.send(Input::Loaded {
            id,
            result: Err(()),
        });
        assert_eq!(ed.menu.loading(), Status::Error);
        assert!(!ed.menu.is_open());
    }

    #[test]
    fn a_menu_refused_open_says_nothing_about_suggestions_as_it_closes() {
        let mut ed = ed();
        ed.refuse_opens = true;
        ed.type_("@a");
        assert!(!ed.menu.is_open());
        ed.wait(0.4);
        assert_eq!(ed.said(), "");
        ed.refuse_opens = false;
        ed.send(Input::SetOpen(true));
        assert!(ed.menu.is_open());
        ed.move_caret(0);
        ed.wait(0.4);
        assert_eq!(ed.said(), "");
    }

    #[test]
    fn a_refused_open_stays_closed_and_the_next_edit_asks_again() {
        let mut ed = ed();
        ed.refuse_opens = true;
        ed.type_("@");
        ed.type_("a");
        assert_eq!(
            ed.opens,
            [
                (true, OpenReason::InputChange),
                (true, OpenReason::InputChange)
            ]
        );
        assert!(!ed.menu.is_open());
        assert!(!ed.press(KeyName::Down));
        assert!(!ed.press(KeyName::Enter));
        assert!(ed.selections.is_empty());
    }

    #[test]
    fn the_first_match_is_highlighted_and_enter_inserts_it_with_a_space() {
        let mut ed = ed();
        ed.type_("hi @car");
        assert_eq!(ed.menu.highlighted(), Some(&"carol"));
        assert!(ed.press(KeyName::Enter));
        assert_eq!(ed.text, "hi @Carol ");
    }

    #[test]
    fn tab_accepts_the_highlighted_suggestion() {
        let mut ed = ed();
        ed.type_("@bo");
        assert!(ed.press(KeyName::Tab));
        assert_eq!(ed.text, "@Bob ");
    }

    #[test]
    fn arrow_keys_move_the_highlight_and_wrap_unless_looping_is_off() {
        let mut ed = ed();
        ed.type_("@");
        assert_eq!(ed.menu.highlighted(), Some(&"alice"));
        ed.press(KeyName::Down);
        assert_eq!(ed.menu.highlighted(), Some(&"alan"));
        ed.press(KeyName::Up);
        ed.press(KeyName::Up);
        assert_eq!(ed.menu.highlighted(), Some(&"dan"));
        ed.press(KeyName::PageUp);
        assert_eq!(ed.menu.highlighted(), Some(&"alice"));
        let mut ed = Ed::new(Config {
            looping: false,
            ..Config::default()
        });
        ed.type_("@");
        ed.press(KeyName::Up);
        assert_eq!(ed.menu.highlighted(), Some(&"alice"));
        ed.press(KeyName::PageDown);
        assert_eq!(ed.menu.highlighted(), Some(&"dan"));
    }

    #[test]
    fn alt_and_command_arrows_stay_the_fields() {
        let mut ed = ed();
        ed.type_("@");
        let alt = Mods {
            alt: true,
            ..Mods::NONE
        };
        let command = Mods {
            primary: true,
            ..Mods::NONE
        };
        assert!(!ed.press_with(KeyName::Down, alt));
        assert!(!ed.press_with(KeyName::Down, command));
        assert_eq!(ed.menu.highlighted(), Some(&"alice"));
        assert!(!ed.press_with(KeyName::Enter, alt));
    }

    #[test]
    fn a_command_or_control_enter_waits_for_the_list_to_close_and_chooses_nothing() {
        let command = Mods {
            primary: true,
            ..Mods::NONE
        };
        let control = Mods {
            secondary: true,
            ..Mods::NONE
        };
        for mods in [command, control] {
            let mut ed = ed();
            ed.type_("@al");
            assert!(ed.press_with(KeyName::Enter, mods), "held: {mods:?}");
            assert!(ed.menu.is_open());
            assert!(ed.selections.is_empty());
            assert_eq!(ed.text, "@al");

            ed.press(KeyName::Escape);
            assert!(!ed.press_with(KeyName::Enter, mods), "let go: {mods:?}");
        }
        for also in [
            Mods {
                shift: true,
                ..command
            },
            Mods {
                alt: true,
                ..command
            },
        ] {
            let mut ed = ed();
            ed.type_("@al");
            assert!(
                !ed.press_with(KeyName::Enter, also),
                "the field's: {also:?}"
            );
        }
    }

    #[test]
    fn a_disabled_item_can_be_highlighted_but_not_chosen() {
        let mut ed = ed();
        ed.type_("@dan");
        assert_eq!(ed.menu.highlighted(), Some(&"dan"));
        assert!(ed.press(KeyName::Enter));
        assert!(ed.selections.is_empty());
        assert_eq!(ed.text, "@dan");
        ed.send(Input::Press("dan"));
        assert_eq!(ed.text, "@dan");
    }

    #[test]
    fn the_highlight_is_heard_only_once_an_arrow_moved_it_and_typing_resets_that() {
        let mut ed = ed();
        ed.type_("@a");
        assert_eq!(ed.menu.highlighted(), Some(&"alice"));
        assert_eq!(ed.menu.active_descendant(), None);
        ed.press(KeyName::Down);
        assert_eq!(ed.menu.active_descendant(), Some(&"alan"));
        ed.type_("l");
        assert_eq!(ed.menu.active_descendant(), None);
        assert_eq!(ed.menu.highlighted(), Some(&"alice"));
        ed.send(Input::Hover("alan"));
        assert_eq!(
            (ed.menu.highlighted(), ed.menu.active_descendant()),
            (Some(&"alan"), None)
        );
    }

    #[test]
    fn a_navigated_highlight_stays_while_its_item_is_listed() {
        let mut ed = ed();
        ed.type_("@a");
        ed.press(KeyName::Down);
        ed.wait(0.4);
        ed.send(Input::Tick);
        assert_eq!(ed.menu.highlighted(), Some(&"alan"));
    }

    #[test]
    fn without_auto_highlight_nothing_is_highlighted_until_an_arrow() {
        let mut ed = Ed::new(Config {
            auto_highlight: false,
            ..Config::default()
        });
        ed.type_("@al");
        assert_eq!(ed.menu.highlighted(), None);
        assert!(ed.press(KeyName::Enter));
        assert!(!ed.press(KeyName::Tab));
        assert!(ed.selections.is_empty());
        ed.press(KeyName::Down);
        assert_eq!(ed.menu.highlighted(), Some(&"alice"));
        ed.type_("a");
        assert_eq!(ed.menu.highlighted(), None);
    }

    #[test]
    fn text_after_the_caret_stays_where_it_was() {
        let mut ed = ed();
        ed.text = "hi  there".into();
        ed.caret = Some(3);
        ed.type_("@al");
        ed.press(KeyName::Enter);
        assert_eq!(ed.text, "hi @Alice  there");
    }

    #[test]
    fn escape_closes_the_list_and_keeps_the_text() {
        let mut ed = ed();
        ed.type_("@al");
        assert!(ed.press(KeyName::Escape));
        assert!(!ed.menu.is_open());
        assert_eq!(ed.text, "@al");
        assert_eq!(ed.opens.last(), Some(&(false, OpenReason::EscapeKey)));
    }

    #[test]
    fn a_dismissed_match_stays_closed_through_caret_moves_and_typing_in_it() {
        let mut ed = ed();
        ed.type_("@al");
        ed.press(KeyName::Escape);
        ed.move_caret(2);
        ed.move_caret(3);
        ed.type_("ice");
        assert!(!ed.menu.is_open());
        ed.press(KeyName::End);
        ed.backspace();
        assert!(!ed.menu.is_open());
        assert_eq!(ed.menu.trigger(), None);
    }

    #[test]
    fn an_edit_before_a_dismissed_match_moves_it_along() {
        let mut ed = ed();
        ed.type_("@al");
        ed.press(KeyName::Escape);
        ed.move_caret(0);
        ed.type_("hi ");
        ed.move_caret(6);
        ed.type_("i");
        assert!(!ed.menu.is_open());
        assert!(ed.send(Input::Shortcut).handled);
        assert!(ed.menu.is_open());
        assert_eq!(ed.menu.current_match(ed.caret).map(|m| m.start), Some(3));
    }

    #[test]
    fn a_new_trigger_after_a_dismissed_one_opens() {
        let mut ed = ed();
        ed.type_("@al");
        ed.press(KeyName::Escape);
        ed.type_(" @bo");
        assert!(ed.menu.is_open());
        assert_eq!(ed.labels(), ["Bob"]);
    }

    #[test]
    fn deleting_and_retyping_the_trigger_opens_it_again() {
        let mut ed = ed();
        ed.type_("@");
        ed.press(KeyName::Escape);
        ed.backspace();
        ed.type_("@");
        assert!(ed.menu.is_open());
    }

    #[test]
    fn the_shortcut_reopens_a_dismissed_match() {
        let mut ed = ed();
        ed.type_("@al");
        ed.press(KeyName::Escape);
        assert!(ed.send(Input::Shortcut).handled);
        assert_eq!(ed.labels(), ["Alice", "Alan"]);
        assert_eq!(ed.opens.last(), Some(&(true, OpenReason::Shortcut)));
        ed.type_("i");
        assert!(ed.menu.is_open());
    }

    #[test]
    fn the_shortcut_with_no_match_at_the_caret_is_left_to_the_field() {
        let mut ed = ed();
        ed.type_("hi");
        assert!(!ed.send(Input::Shortcut).handled);
    }

    #[test]
    fn with_an_empty_part_nothing_matching_keeps_the_list_open() {
        let mut ed = Ed::new(Config {
            empty_part: true,
            ..Config::default()
        });
        ed.type_("@zz");
        assert!(ed.menu.is_open());
        ed.wait(0.4);
        assert_eq!(ed.said(), "No matches");
        ed.press(KeyName::Escape);
        assert!(!ed.menu.is_open());
        ed.send(Input::Shortcut);
        assert!(ed.menu.is_open());
    }

    #[test]
    fn home_and_end_close_the_menu_and_are_left_to_the_field() {
        let mut ed = ed();
        ed.type_("@al");
        assert!(!ed.press(KeyName::Home));
        assert!(!ed.menu.is_open());
        assert_eq!(ed.opens.last(), Some(&(false, OpenReason::CaretMove)));
    }

    #[test]
    fn a_command_with_arguments_asks_for_each_one_and_enter_finishes_with_them() {
        let mut ed = ed();
        ed.type_("/mo");
        ed.press(KeyName::Enter);
        assert_eq!(ed.text, "/model ");
        assert_eq!(ed.labels(), ["opus", "sonnet", "haiku"]);
        assert_eq!(ed.menu.hint(), "<model> <effort>");
        assert_eq!(ed.menu.argument(), Some("model"));
        assert_eq!(ed.menu.anchor(), Some(7));
        ed.press(KeyName::Tab);
        assert_eq!(ed.text, "/model opus ");
        assert_eq!(ed.labels(), ["low", "medium", "high"]);
        assert_eq!(ed.menu.hint(), "<effort>");
        ed.type_("hi");
        assert_eq!(ed.menu.hint(), "");
        ed.press(KeyName::Enter);
        assert_eq!(ed.text, "/model opus high ");
        let selection = &ed.selections[0];
        assert_eq!(selection.key, "model");
        let arguments = [
            ("model".into(), "opus".into()),
            ("effort".into(), "high".into()),
        ];
        assert_eq!(selection.arguments, arguments);
        assert!(!ed.menu.is_open());
        let reported: Vec<_> = ed
            .queries
            .iter()
            .map(|(q, _, a)| (q.as_str(), a.as_deref()))
            .collect();
        assert_eq!(
            reported,
            [("mo", None), ("", Some("model")), ("hi", Some("effort"))]
        );
    }

    #[test]
    fn enter_finishes_once_only_optional_arguments_are_left() {
        let mut ed = ed();
        ed.type_("/model");
        ed.press(KeyName::Enter);
        ed.type_("son");
        ed.press(KeyName::Enter);
        assert_eq!(
            ed.selections[0].arguments,
            [("model".into(), "sonnet".into())]
        );
        assert_eq!(ed.text, "/model sonnet ");
    }

    #[test]
    fn typed_text_is_a_value_unless_custom_values_are_off_and_a_required_one_needs_a_value() {
        let mut ed = ed();
        ed.type_("/model");
        ed.press(KeyName::Enter);
        ed.type_("zzz");
        assert!(!ed.menu.is_open());
        assert!(ed.press(KeyName::Enter));
        assert_eq!(ed.text, "/model zzz ");
        assert_eq!(ed.selections[0].arguments, [("model".into(), "zzz".into())]);
        let strict = Argument {
            required: true,
            allow_custom_value: false,
            items: choices(&["opus"]),
            ..Argument::new("model")
        };
        let model = Item {
            arguments: vec![strict],
            ..item("model", "model")
        };
        let mut ed = Ed::new(Config::default());
        ed.menu = TriggerMenu::new(
            vec![Trigger::new("/", Items::Data(vec![model.into()]))],
            Config::default(),
        );
        ed.type_("/model");
        ed.press(KeyName::Enter);
        ed.type_("zzz");
        assert!(ed.press(KeyName::Enter));
        assert!(ed.selections.is_empty());
        assert_eq!(
            (ed.text.as_str(), ed.menu.argument()),
            ("/model zzz", Some("model"))
        );
    }

    #[test]
    fn a_free_text_argument_shows_no_list_and_enter_takes_the_typed_text() {
        let mut ed = ed();
        ed.type_("/sea");
        ed.press(KeyName::Enter);
        assert_eq!(ed.text, "/search ");
        assert!(!ed.menu.is_open());
        assert_eq!(ed.menu.hint(), "<query>");
        ed.wait(0.4);
        assert_eq!(ed.said(), "query. <query>");
        ed.type_("weather in Paris");
        ed.press(KeyName::Enter);
        let arguments = [("query".into(), "weather in Paris".into())];
        assert_eq!(ed.selections[0].arguments, arguments);
        assert_eq!(ed.text, "/search weather in Paris ");
    }

    #[test]
    fn backspace_past_an_arguments_start_goes_back_a_level() {
        let mut ed = ed();
        ed.type_("/model");
        ed.press(KeyName::Enter);
        ed.press(KeyName::Tab);
        assert_eq!(ed.text, "/model opus ");
        ed.backspace();
        assert_eq!(ed.labels(), ["opus"]);
        assert_eq!(ed.menu.argument(), Some("model"));
        for _ in 0..5 {
            ed.backspace();
        }
        assert_eq!(ed.labels(), ["model"]);
        assert_eq!(ed.menu.argument(), None);
    }

    #[test]
    fn escape_in_an_argument_keeps_the_inserted_text() {
        let mut ed = ed();
        ed.type_("/model");
        ed.press(KeyName::Enter);
        assert!(ed.menu.is_open());
        ed.press(KeyName::Escape);
        assert_eq!(ed.text, "/model ");
        assert!(!ed.menu.is_open());
        ed.type_("x");
        assert!(!ed.menu.is_open());
    }

    #[test]
    fn an_item_that_submits_asks_once_inserted_and_tab_never_submits() {
        let mut ed = ed();
        ed.type_("/sen");
        ed.press(KeyName::Enter);
        assert_eq!((ed.text.as_str(), ed.submits), ("/send ", 1));
        let mut ed = Ed::new(Config::default());
        ed.type_("/sen");
        ed.press(KeyName::Tab);
        assert_eq!((ed.text.as_str(), ed.submits), ("/send ", 0));
    }

    #[test]
    fn after_continue_lists_the_same_items_for_the_text_after_the_insertion() {
        let mut ed = ed();
        ed.type_("+de");
        ed.press(KeyName::Enter);
        assert_eq!(ed.text, "+design ");
        assert!(ed.menu.is_open());
        assert_eq!(ed.menu.trigger(), Some("+"));
        assert_eq!(ed.menu.anchor(), Some(8));
        ed.type_("dev");
        assert_eq!(ed.labels(), ["dev"]);
        ed.press(KeyName::Enter);
        assert_eq!(ed.text, "+design dev ");
        ed.type_("!");
        assert!(!ed.menu.is_open());
        assert_eq!(ed.menu.trigger(), None);
    }

    #[test]
    fn the_status_says_the_count_once_typing_pauses_and_a_repeat_ends_with_a_no_break_space() {
        let mut ed = ed();
        ed.type_("@a");
        ed.wait(0.2);
        assert_eq!(ed.said(), "");
        ed.wait(0.2);
        assert_eq!(
            ed.said(),
            "4 suggestions. Up and Down to choose, Enter to insert"
        );
        ed.type_("li");
        ed.wait(0.4);
        assert_eq!(
            ed.said(),
            "1 suggestion. Up and Down to choose, Enter to insert"
        );
        ed.send(Input::SetOpen(true));
        ed.type_("c");
        ed.wait(0.4);
        assert_eq!(
            ed.said(),
            "1 suggestion. Up and Down to choose, Enter to insert\u{A0}"
        );
        ed.type_("/");
        ed.wait(0.4);
        assert_eq!(ed.said(), "");
    }

    #[test]
    fn the_status_offers_tab_for_the_next_argument() {
        let mut ed = ed();
        ed.type_("/model");
        ed.press(KeyName::Enter);
        ed.wait(0.4);
        let said = "3 suggestions. Up and Down to choose, Enter to insert, Tab for the next";
        assert_eq!(ed.said(), said);
    }

    #[test]
    fn an_input_method_opens_nothing_until_it_commits() {
        let mut ed = ed();
        ed.composing = true;
        ed.type_("＠");
        assert!(!ed.menu.is_open());
        assert!(!ed.send(Input::Shortcut).handled);
        ed.composing = false;
        ed.send(Input::Edited {
            edit: Edit {
                range: 0..3,
                inserted: 3,
            },
            by: Author::User,
        });
        assert!(ed.menu.is_open());
        ed.type_("al");
        ed.press(KeyName::Enter);
        assert_eq!(ed.text, "@Alice ");
    }

    #[test]
    fn keys_wait_while_an_input_method_composes() {
        let mut ed = ed();
        ed.type_("@");
        ed.composing = true;
        assert!(!ed.press(KeyName::Down));
        assert!(!ed.press(KeyName::Enter));
        assert!(ed.selections.is_empty());
    }

    #[test]
    fn a_full_width_trigger_is_replaced_whole() {
        let mut ed = ed();
        ed.type_("hi ＠al");
        assert_eq!(
            ed.menu.current_match(ed.caret).map(|m| (m.start, m.end)),
            Some((3, 8))
        );
        ed.press(KeyName::Enter);
        assert_eq!(ed.text, "hi @Alice ");
    }

    #[test]
    fn a_refused_dismissal_keeps_the_list_open_and_reports_on_purpose_ones() {
        let mut ed = ed();
        ed.dismissible = false;
        ed.type_("@al");
        assert!(ed.press(KeyName::Escape));
        for reason in [
            Dismissal::OutsidePress,
            Dismissal::FocusOut,
            Dismissal::WindowBlur,
        ] {
            ed.send(Input::Dismiss {
                reason,
                dismissible: false,
            });
        }
        assert!(ed.menu.is_open());
        assert_eq!(ed.refused, [Dismissal::EscapeKey, Dismissal::OutsidePress]);
        ed.send(Input::Dismiss {
            reason: Dismissal::OutsidePress,
            dismissible: true,
        });
        assert_eq!(ed.opens.last(), Some(&(false, OpenReason::OutsidePress)));
        ed.type_("i");
        assert!(ed.menu.is_open());
    }

    #[test]
    fn focus_leaving_and_window_blur_close_with_their_reasons() {
        let mut ed = ed();
        ed.type_("@al");
        let blur = Dismissal::WindowBlur;
        ed.send(Input::Dismiss {
            reason: blur,
            dismissible: true,
        });
        assert_eq!(ed.opens.last(), Some(&(false, OpenReason::WindowBlur)));
        ed.type_("i");
        let out = Dismissal::FocusOut;
        ed.send(Input::Dismiss {
            reason: out,
            dismissible: true,
        });
        assert_eq!(ed.opens.last(), Some(&(false, OpenReason::FocusOut)));
    }

    #[test]
    fn the_controller_types_the_trigger_and_opens_it() {
        let mut ed = ed();
        ed.type_("hi ");
        ed.send(Input::Open { trigger: Some("@") });
        assert_eq!(ed.text, "hi @");
        assert!(ed.menu.is_open());
        assert_eq!(ed.opens.last(), Some(&(true, OpenReason::Imperative)));
        ed.send(Input::Close);
        ed.send(Input::Open { trigger: None });
        assert_eq!(ed.text, "hi @");
        assert!(ed.menu.is_open());
    }

    #[test]
    fn the_controller_inserts_over_the_match_or_at_the_caret() {
        let mut ed = ed();
        ed.type_("hi @al");
        ed.send(Input::Insert("today"));
        assert_eq!(ed.text, "hi today");
        assert_eq!(ed.opens.last(), Some(&(false, OpenReason::ItemPress)));
        ed.send(Input::Insert("!"));
        assert_eq!(ed.text, "hi today!");
    }

    #[test]
    fn the_default_text_joins_each_chosen_suggestions_key() {
        let mut menu = TriggerMenu::new(
            vec![Trigger::new(
                "/",
                Items::Data(vec![
                    Item {
                        arguments: vec![Argument {
                            items: Some(Items::Data(vec![item("u1", "Ada").into()])),
                            ..Argument::new("who")
                        }],
                        ..item("ping", "ping")
                    }
                    .into(),
                ]),
            )],
            Config::default(),
        );
        let text = "/ping Ada";
        let field = Field {
            text,
            caret: Some(9),
            composing: false,
        };
        let enter = KeyPress {
            key: KeyName::Enter,
            mods: Mods::NONE,
            repeat: false,
            now: 0.0,
        };
        let typed = Field {
            text: "/pi",
            caret: Some(3),
            ..field
        };
        let edit = Edit::between("/p", "/pi");
        let _ = menu.apply(
            typed,
            0.0,
            Input::Edited {
                edit,
                by: Author::User,
            },
        );
        let _ = menu.apply(typed, 0.0, Input::Key(enter));
        let edit = Edit::between("/ping ", text);
        let _ = menu.apply(
            field,
            0.0,
            Input::Edited {
                edit,
                by: Author::User,
            },
        );
        let selection = menu.apply(field, 0.0, Input::Key(enter)).selection.unwrap();
        assert_eq!(selection.text, "/ping u1 ");
    }

    #[test]
    fn edits_between_two_texts_cover_whole_chars() {
        assert_eq!(
            Edit::between("hi", "hi @"),
            Edit {
                range: 2..2,
                inserted: 2
            }
        );
        assert_eq!(
            Edit::between("aa", "aaa"),
            Edit {
                range: 2..2,
                inserted: 1
            }
        );
        assert_eq!(
            Edit::between("a😀b", "a😁b"),
            Edit {
                range: 1..5,
                inserted: 4
            }
        );
        assert_eq!(
            Edit::between("@al", "@"),
            Edit {
                range: 1..3,
                inserted: 0
            }
        );
    }

    #[test]
    fn an_edit_that_replaces_the_command_ends_argument_entry_and_keeps_the_apps_text() {
        let mut ed = ed();
        ed.type_("/mo");
        ed.press(KeyName::Enter);
        assert_eq!(
            (ed.text.as_str(), ed.menu.argument()),
            ("/model ", Some("model"))
        );
        let text = "😀😀 looking";
        ed.replace(0..ed.text.len(), text, Author::App);
        assert_eq!((ed.menu.trigger(), ed.menu.argument()), (None, None));
        assert!(!ed.press(KeyName::Enter));
        assert_eq!(ed.text, text);
        assert!(ed.selections.is_empty());
    }

    #[test]
    fn backspace_across_two_argument_starts_goes_back_to_the_command() {
        let mut ed = ed();
        ed.type_("/mo");
        ed.press(KeyName::Enter);
        ed.press(KeyName::Tab);
        assert_eq!(
            (ed.text.as_str(), ed.menu.argument()),
            ("/model opus ", Some("effort"))
        );
        ed.replace(6..12, "", Author::User);
        assert_eq!(ed.menu.argument(), None);
        assert_eq!((ed.menu.query(), ed.menu.anchor()), ("model", Some(0)));
        assert_eq!(ed.labels(), ["model"]);
        assert!(ed.offsets_fit());
    }

    #[test]
    fn an_edit_that_reaches_a_continued_level_finds_the_match_at_the_caret_again() {
        let mut ed = ed();
        ed.type_("+de");
        ed.press(KeyName::Enter);
        assert_eq!((ed.text.as_str(), ed.menu.anchor()), ("+design ", Some(8)));
        ed.replace(7..8, "א", Author::User);
        assert_eq!(ed.text, "+designא");
        assert_eq!((ed.menu.anchor(), ed.menu.query()), (Some(0), "designא"));
        assert!(ed.offsets_fit());
    }

    #[test]
    fn an_edit_before_the_match_moves_its_argument_starts_along() {
        let mut ed = ed();
        ed.type_("/mo");
        ed.press(KeyName::Enter);
        ed.text.insert_str(0, "😀 ");
        ed.caret = Some(ed.text.len());
        let edit = Edit {
            range: 0..0,
            inserted: "😀 ".len(),
        };
        ed.send(Input::Edited {
            edit,
            by: Author::App,
        });
        assert_eq!(
            (ed.menu.argument(), ed.menu.anchor()),
            (Some("model"), Some(12))
        );
        ed.press(KeyName::Enter);
        assert_eq!(ed.text, "😀 /model opus ");
        assert_eq!(ed.selections[0].range, 5..17);
    }

    #[test]
    fn random_edits_keep_every_offset_on_a_char_boundary() {
        let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
        let mut random = |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 33) as usize % n.max(1)
        };
        let pieces = ["/mo", "@al", "+de", "😀", "א", " ", "a", "", "#d"];
        let keys = [KeyName::Enter, KeyName::Tab, KeyName::Down, KeyName::Escape];
        for _ in 0..300 {
            let mut ed = ed();
            for _ in 0..30 {
                let chars: Vec<usize> = (ed.text.char_indices().map(|(at, _)| at))
                    .chain([ed.text.len()])
                    .collect();
                match random(3) {
                    0 => ed.press(keys[random(keys.len())]),
                    _ => {
                        let start = chars[random(chars.len())];
                        let ends: Vec<usize> =
                            chars.iter().copied().filter(|&at| at >= start).collect();
                        let end = ends[random(ends.len())];
                        let by = [Author::User, Author::App][random(2)];
                        ed.replace(start..end, pieces[random(pieces.len())], by);
                        true
                    }
                };
                assert!(ed.offsets_fit(), "{:?} {:?}", ed.text, ed.menu.anchor());
                for selection in &ed.selections {
                    assert!(selection.range.start <= selection.range.end);
                }
            }
        }
    }

    fn access() -> Trigger<Key> {
        let access = Argument {
            required: true,
            allow_custom_value: false,
            items: Some(Items::Data(vec![
                item("allowed", "allowed").into(),
                Item {
                    disabled: true,
                    ..item("blocked", "blocked")
                }
                .into(),
            ])),
            ..Argument::new("access")
        };
        let pick = Item {
            arguments: vec![access],
            ..item("pick", "pick")
        };
        Trigger::new("/", Items::Data(vec![pick.into()]))
    }

    #[test]
    fn enter_tab_and_a_press_never_choose_a_disabled_argument_suggestion() {
        let mut ed = Ed::with(vec![access()], Config::default());
        ed.type_("/pi");
        ed.press(KeyName::Enter);
        assert_eq!(ed.text, "/pick ");
        ed.press(KeyName::Down);
        assert_eq!(ed.menu.highlighted(), Some(&"blocked"));
        ed.press(KeyName::Enter);
        ed.press(KeyName::Tab);
        ed.send(Input::Press("blocked"));
        assert_eq!(ed.text, "/pick ");
        assert!(ed.selections.is_empty());
        ed.send(Input::Press("allowed"));
        assert_eq!(ed.text, "/pick allowed ");
        let chosen = &ed.selections[0].arguments;
        assert_eq!(*chosen, [("access".to_owned(), "allowed".to_owned())]);
    }

    #[test]
    fn a_refused_close_puts_the_match_its_rows_and_its_highlight_back() {
        let closes = [
            Input::Dismiss {
                reason: Dismissal::EscapeKey,
                dismissible: true,
            },
            Input::Dismiss {
                reason: Dismissal::OutsidePress,
                dismissible: true,
            },
            Input::Dismiss {
                reason: Dismissal::FocusOut,
                dismissible: true,
            },
            Input::Dismiss {
                reason: Dismissal::WindowBlur,
                dismissible: true,
            },
            Input::Close,
            Input::SetOpen(false),
        ];
        for close in closes {
            let mut ed = ed();
            ed.type_("@al");
            ed.press(KeyName::Down);
            ed.refuse_closes = true;
            ed.send(close.clone());
            assert!(ed.menu.is_open(), "{close:?}");
            assert_eq!((ed.menu.trigger(), ed.menu.query()), (Some("@"), "al"));
            assert_eq!(ed.labels(), ["Alice", "Alan"]);
            assert_eq!(ed.menu.active_descendant(), Some(&"alan"));
            ed.wait(0.4);
            assert_eq!(
                ed.said(),
                "2 suggestions. Up and Down to choose, Enter to insert"
            );
            ed.press(KeyName::Enter);
            assert_eq!(ed.text, "@Alan ", "{close:?}");
        }
    }

    #[test]
    fn a_refused_escape_leaves_the_match_undismissed() {
        let mut ed = ed();
        ed.type_("@al");
        ed.refuse_closes = true;
        ed.press(KeyName::Escape);
        ed.refuse_closes = false;
        ed.send(Input::Close);
        ed.type_("i");
        assert!(ed.menu.is_open());
    }

    #[test]
    fn a_refused_close_restarts_the_load_it_stopped() {
        let mut ed = ed();
        ed.type_("#d");
        ed.wait(0.2);
        assert_eq!(ed.loads.len(), 1);
        ed.refuse_closes = true;
        ed.press(KeyName::Escape);
        assert_eq!(ed.aborts, [ed.loads[0].request.id]);
        assert!(ed.menu.is_open());
        assert_eq!(ed.menu.loading(), Status::Loading);
        ed.wait(0.2);
        assert_eq!(ed.loads.len(), 2);
        let load = ed.loads[1].clone();
        assert_eq!(load.request.query, "d");
        let items = vec![item("dev", "dev").into()];
        ed.send(Input::Loaded {
            id: load.request.id,
            result: Ok(items),
        });
        assert_eq!(ed.labels(), ["dev"]);
    }

    #[test]
    fn a_refused_close_after_an_edit_a_caret_move_or_a_choice_that_ended_the_match_stays() {
        let mut ed = ed();
        ed.refuse_closes = true;
        ed.type_("@al");
        ed.type_("!");
        assert!(!ed.menu.is_open());
        assert_eq!(ed.menu.trigger(), None);
        ed.replace(0..4, "hi @al", Author::User);
        assert!(ed.menu.is_open());
        ed.move_caret(0);
        assert!(!ed.menu.is_open());
        assert_eq!(ed.menu.trigger(), None);
        ed.move_caret(6);
        ed.send(Input::Shortcut);
        ed.press(KeyName::Enter);
        assert_eq!(ed.text, "hi @Alice ");
        assert!(!ed.menu.is_open());
        assert_eq!(ed.menu.rows().count(), 0);
    }

    #[test]
    fn an_apps_edit_never_opens_the_list_of_a_current_match() {
        let mut ed = ed();
        ed.type_("@zz");
        assert!(!ed.menu.is_open());
        assert_eq!(ed.menu.trigger(), Some("@"));
        ed.replace(1..3, "al", Author::App);
        assert!(!ed.menu.is_open());
        ed.type_("i");
        assert!(ed.menu.is_open());
    }

    #[test]
    fn a_load_that_lands_after_an_apps_edit_keeps_a_closed_list_closed() {
        let mut ed = ed();
        let land = |ed: &mut Ed, labels: &[Key]| {
            ed.wait(0.2);
            let id = ed.loads.last().unwrap().request.id;
            let items = labels
                .iter()
                .map(|&label| item(label, label).into())
                .collect();
            ed.send(Input::Loaded {
                id,
                result: Ok(items),
            });
        };
        ed.type_("#d");
        land(&mut ed, &[]);
        assert!(!ed.menu.is_open());
        ed.replace(2..2, "e", Author::App);
        land(&mut ed, &["dev"]);
        assert!(!ed.menu.is_open());
        assert_eq!(ed.menu.trigger(), Some("#"));
        ed.send(Input::Shortcut);
        assert!(ed.menu.is_open());
    }

    #[test]
    fn an_apps_edit_while_it_answers_moves_the_choice_or_drops_its_write() {
        let cases = [
            ("hi @al", (0..2, "hello"), "hello @Alice ", Some(13)),
            ("@al", (3..3, " x"), "@Alice  x", Some(7)),
            ("@al", (1..3, "bo"), "@bo", Some(3)),
        ];
        for (typed, edit, written, caret) in cases {
            let mut ed = ed();
            ed.type_(typed);
            ed.edit_on_select = Some(edit);
            ed.press(KeyName::Enter);
            assert_eq!(ed.text, written);
            assert_eq!(ed.caret, caret);
            assert!(!ed.menu.is_open());
        }
    }

    #[test]
    fn an_apps_edit_that_changes_no_text_keeps_the_choice_it_answers() {
        let mut ed = ed();
        ed.type_("hi @al");
        ed.edit_on_select = Some((4..4, ""));
        ed.press(KeyName::Enter);
        assert_eq!(ed.text, "hi @Alice ");
    }

    #[test]
    fn the_menu_is_send_and_sync() {
        fn shared<T: Send + Sync>() {}
        shared::<TriggerMenu<String>>();
    }
}
