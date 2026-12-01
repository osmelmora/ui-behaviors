//! An editable combobox keeps three things apart: the committed value, the text being typed
//! (the draft) and the highlighted option. Typing changes only the draft. A choice or, with
//! `allow_custom_value`, a close commits; every other close puts the draft back.
//!
//! The field's text lives in the host's editor. The host tells the machine what the user did
//! to it ([`Input::Edited`], then [`Input::Synchronize`]) and carries out each
//! [`EditorWrite`] the machine hands back. The open phase is a [`Popup`] the caller passes
//! in. One open's state is stamped with that popup's [`Session`], so a popup closed by
//! anything else (focus leaving, window blur, a parent closing) is settled by the next input:
//! the draft is committed or put back exactly once.

use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt::{self, Debug};
use std::hash::Hash;
use std::num::NonZeroUsize;
use std::ops::Range;

use crate::fuzzy;
use crate::nav::{self, Disabled, Policy};
use crate::popup::{
    self, Change, CloseReason, Opener, OpeningKey, Popup, PopupKind, PopupPolicy, Session,
};
pub use crate::select::ValueChange;
use crate::{
    Announcement, Collection, Direction, Effect, KeyName, KeyPress, ListTarget, Mods, Navigation,
    RowKind,
};

/// A combobox's value, as the app sets and receives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value<K> {
    /// No value. The field shows no text for it.
    Empty,
    /// The option holding this key.
    Option(K),
    /// Text that is no option's, for a combobox that allows it.
    Custom(String),
}

impl<K> Value<K> {
    /// The value, borrowed.
    pub fn as_ref(&self) -> ValueRef<'_, K> {
        match self {
            Value::Empty => ValueRef::Empty,
            Value::Option(key) => ValueRef::Option(key),
            Value::Custom(text) => ValueRef::Custom(text),
        }
    }
}

/// A combobox's value, borrowed: what [`Combobox::value`] returns.
#[derive(Debug, PartialEq, Eq)]
pub enum ValueRef<'a, K> {
    /// No value.
    Empty,
    /// The option holding this key.
    Option(&'a K),
    /// Text that is no option's.
    Custom(&'a str),
}

impl<K> Clone for ValueRef<'_, K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K> Copy for ValueRef<'_, K> {}

impl<K: Clone> ValueRef<'_, K> {
    /// An owned copy of the value.
    pub fn to_value(self) -> Value<K> {
        match self {
            ValueRef::Empty => Value::Empty,
            ValueRef::Option(key) => Value::Option(key.clone()),
            ValueRef::Custom(text) => Value::Custom(text.to_owned()),
        }
    }
}

/// Which rows are listed for the typed text. Until something is typed every row is listed,
/// whatever the filter, and a close, a choice, a clear and a value the app sets each start
/// that over.
///
/// The filter reads options only. While it filters, a group header is listed only when an
/// option of its group is, and a separator only between two listed rows, the last one of any
/// run, as vercel's `filterData` keeps them: no group shows empty, and no separator leads,
/// trails or doubles. Vercel hides a separator written as markup whenever the list filters;
/// a [`Collection`] has no markup, so every separator follows the rule for data. Vercel also
/// lists every row as written while the typed text is only spaces; here that text filters as
/// any other does, except under [`Filter::Fuzzy`].
///
/// Each listed option carries the parts of its label the text matched, for the kit to mark
/// ([`Presentation::matched`]).
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub enum Filter {
    /// The label contains the trimmed text, ignoring case by `char::to_lowercase`. Accents
    /// are not folded.
    Contains,
    /// The app's matcher over an option's label and the typed text, for accent folding or
    /// prefix matching.
    Custom(fn(label: &str, query: &str) -> bool),
    /// The label holds the typed text's characters in order, ignoring case as
    /// [`Filter::Contains`] does. Listed options are ranked by [`fuzzy::score`] as vercel's
    /// `rankData` ranks them. A group's options are listed best first under its header. Each
    /// group and each option in no group is an entry, ranked by its best option, best first.
    /// Options and entries that score the same keep the app's order. When no entry scores
    /// better than the one before it in the app's order, the entries keep that order and the
    /// separators follow the rule above. Otherwise no separator is listed. Text of only spaces
    /// lists every row as written.
    ///
    /// Vercel ranks an option in no group among the groups. Here, once ranking moves an entry,
    /// the options in no group come before every group, ranked among themselves. A
    /// [`Collection`] ends a group only at a separator or the next header, and ranking drops
    /// the separators, so an option in no group listed after a group would read as one of its
    /// options.
    Fuzzy,
    /// The app filters its own rows from [`Combobox::filter_query`]: every row is listed, its
    /// group headers and separators as the app leaves them.
    Off,
}

/// How a combobox takes its value and lists its options. The default takes its value from the
/// list only, completes nothing, highlights nothing as the user types, and filters by
/// [`Filter::Contains`].
#[derive(Clone, Copy, Debug)]
pub struct Config {
    /// Typed text that is no option's label becomes the value when the list closes. A
    /// completion shown after it is part of that text, unless Escape closed the list.
    pub allow_custom_value: bool,
    /// Typing at the end of the text completes the first listed option that starts with it, the
    /// added part selected. When that option's label is the text itself, nothing is added.
    /// Enter then commits the option the field spells.
    pub inline: bool,
    /// Typing highlights the first listed option.
    pub auto_highlight: bool,
    /// Which rows are listed for the typed text.
    pub filter: Filter,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            allow_custom_value: false,
            inline: false,
            auto_highlight: false,
            filter: Filter::Contains,
        }
    }
}

/// A value the app offered that the combobox can't hold.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum InvalidValue<K> {
    /// No option holds this key: no row does, or the row that does is a group header or a
    /// separator.
    MissingOption(K),
    /// Text for a combobox whose value comes from the list only.
    CustomNotAllowed,
}

impl<K: Debug> fmt::Display for InvalidValue<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            InvalidValue::MissingOption(key) => write!(f, "no option has the key {key:?}"),
            InvalidValue::CustomNotAllowed => {
                write!(f, "this combobox takes its value from the list only")
            }
        }
    }
}

impl<K: Debug> std::error::Error for InvalidValue<K> {}

/// A press on one of the combobox's parts or options, or a request from the app.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Action<K> {
    /// Opens the list with nothing highlighted and asks for focus in the field.
    Open,
    /// A trigger button's press: [`Action::Open`], or a close.
    Toggle,
    /// Closes the list, when its policy allows the reason. The draft is committed or put back
    /// as for any close.
    Close(CloseReason),
    /// A press on the option holding this key.
    Choose(K),
    /// A clear button's press: no value, no text. The list neither opens nor closes.
    Clear,
    /// Disables or enables the combobox. Disabling closes the list, and a disabled combobox
    /// takes no key and no other action.
    SetDisabled(bool),
}

/// What one change to the field's text did. Only an insertion can be completed inline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditKind {
    /// The change added text, in place of the selection or not.
    Insertion,
    /// The change only removed text.
    Deletion,
}

impl EditKind {
    /// Reads one change off the field as it was just before it, `before` with the bytes
    /// `selected`, and its text `after`. Text put where the selection was, or anywhere when
    /// the change is no replacement of the selection, is an insertion. A change that only
    /// removes is a deletion.
    pub fn classify(before: &str, selected: Range<usize>, after: &str) -> Self {
        let over_selection = (!selected.is_empty())
            .then(|| before.get(..selected.start).zip(before.get(selected.end..)))
            .flatten()
            .and_then(|(head, tail)| after.strip_prefix(head)?.strip_suffix(tail));
        let inserted = match over_selection {
            Some(inserted) => inserted.len(),
            None => {
                let head = common_prefix(before, after);
                let (before, after) = (&before[head..], &after[head..]);
                after.len() - common_suffix(before, after)
            }
        };
        match inserted {
            0 => EditKind::Deletion,
            _ => EditKind::Insertion,
        }
    }
}

fn common_prefix(a: &str, b: &str) -> usize {
    a.chars()
        .zip(b.chars())
        .take_while(|(x, y)| x == y)
        .map(|(x, _)| x.len_utf8())
        .sum()
}

fn common_suffix(a: &str, b: &str) -> usize {
    a.chars()
        .rev()
        .zip(b.chars().rev())
        .take_while(|(x, y)| x == y)
        .map(|(x, _)| x.len_utf8())
        .sum()
}

/// The user changed the field's text: typing, a paste, a cut, an undo, an input method's
/// commit, an assistive technology's set value.
#[derive(Clone, Debug)]
pub struct ObservedEdit {
    /// The popup's session as the change arrived. An edit made in a session that has since
    /// ended never opens the list again.
    pub session: Session,
    /// The whole text after the change. A completion that was showing is typed text now.
    pub text: String,
    /// The last change's kind, when several arrived together.
    pub kind: EditKind,
}

/// The field as the host reads it now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Field {
    /// It holds keyboard focus in a window that is active.
    pub active: bool,
    /// Byte offset of a collapsed caret in the field's text, or `None` when text is selected.
    pub caret: Option<usize>,
    /// An input method is composing in it. An edit then completes nothing inline.
    pub composing: bool,
}

/// An input to [`Combobox::apply`]: an action, a key in the field, a hover, or what the host
/// read off the field.
#[non_exhaustive]
pub enum Input<'a, K> {
    /// A press on a part or an option, or a request from the app.
    Action(Action<K>),
    /// A key pressed in the field. Down, Up and Alt+Down open the list; in the open list the
    /// arrows and paging move the highlight, Enter commits, and Escape, Alt+Up and Tab close it.
    Key {
        /// The key and its modifiers.
        press: KeyPress<'a>,
        /// An input method is composing: every key is its own.
        composing: bool,
        /// The rows PageUp and PageDown move.
        page: NonZeroUsize,
    },
    /// The pointer is over the option holding this key.
    Hover(K),
    /// Records the text and nothing else, so the app can filter its own rows for
    /// [`Combobox::filter_query`] before they are read. Always followed by
    /// [`Input::Synchronize`].
    Edited(ObservedEdit),
    /// Brings the machine level with the popup and the field: settles a session something
    /// else ended, opens the list for a fresh edit while the field is active, closes it when
    /// the field is not, and reads the rows as they are now. The host sends it from its
    /// poll, and before any other input when an edit is waiting.
    Synchronize(Field),
}

/// Text for the host to put in the field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditorWrite {
    /// The committed value's text, caret at the end. The field then holds no user edit.
    Committed(String),
    /// What the user typed and a completion after it, selected. The field still holds a
    /// user edit. An empty `suffix` leaves the caret at the end.
    Draft {
        /// What the user typed, with any completion they accepted.
        typed: String,
        /// The completion to show after it, selected. Empty when there is none.
        suffix: String,
    },
}

/// What one input did. Write the field, store the popup back, carry out the effects, then tell
/// the app of a change the user made.
#[must_use = "write the field, commit the popup, carry out the effects, then notify the app"]
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome<K> {
    /// The input was the combobox's: consume it.
    pub handled: bool,
    /// State the view reads changed.
    pub changed: bool,
    /// Whether the committed value changed, and who changed it. Tell the app only of
    /// [`ValueChange::User`].
    pub value: ValueChange,
    /// Text to put in the field, when it changes.
    pub editor: Option<EditorWrite>,
    /// The popup's open or close, when the input made one.
    pub popup: Option<Change>,
    /// Focus for the field ([`ListTarget::Owner`]), an option to scroll into view, and the
    /// count of listed options to announce.
    pub effects: Vec<Effect<ListTarget<K>>>,
}

impl<K> Outcome<K> {
    fn new(handled: bool) -> Self {
        Outcome {
            handled,
            changed: false,
            value: ValueChange::None,
            editor: None,
            popup: None,
            effects: Vec::new(),
        }
    }

    fn changed() -> Self {
        Outcome {
            changed: true,
            ..Outcome::new(false)
        }
    }

    fn consumed(mut self) -> Self {
        self.handled = true;
        self
    }

    fn then(mut self, next: Outcome<K>) -> Self {
        self.handled |= next.handled;
        self.changed |= next.changed;
        if next.value != ValueChange::None {
            self.value = next.value;
        }
        self.editor = next.editor.or(self.editor);
        self.popup = next.popup.or(self.popup);
        self.effects.extend(next.effects);
        self
    }
}

#[derive(Clone, Debug)]
struct Choice<K> {
    key: K,
    label_when_chosen: String,
}

#[derive(Clone, Debug)]
struct NonEmptyText(String);

impl NonEmptyText {
    fn parse(text: &str) -> Option<Self> {
        (!text.is_empty()).then(|| NonEmptyText(text.to_owned()))
    }
}

#[derive(Clone, Debug)]
enum Stored<K> {
    Empty,
    Choice(Choice<K>),
    Text(NonEmptyText),
}

#[derive(Clone, Debug)]
enum Committed<K> {
    ListOnly(Option<Choice<K>>),
    ListOrText(Stored<K>),
}

impl<K: Clone + Eq + Hash + Debug> Committed<K> {
    fn value(&self) -> ValueRef<'_, K> {
        match self {
            Committed::ListOnly(None) | Committed::ListOrText(Stored::Empty) => ValueRef::Empty,
            Committed::ListOnly(Some(choice)) | Committed::ListOrText(Stored::Choice(choice)) => {
                ValueRef::Option(&choice.key)
            }
            Committed::ListOrText(Stored::Text(text)) => ValueRef::Custom(&text.0),
        }
    }

    fn text(&self) -> &str {
        match self {
            Committed::ListOnly(None) | Committed::ListOrText(Stored::Empty) => "",
            Committed::ListOnly(Some(choice)) | Committed::ListOrText(Stored::Choice(choice)) => {
                &choice.label_when_chosen
            }
            Committed::ListOrText(Stored::Text(text)) => &text.0,
        }
    }

    fn choice(&self) -> Option<&K> {
        match self.value() {
            ValueRef::Option(key) => Some(key),
            ValueRef::Empty | ValueRef::Custom(_) => None,
        }
    }

    fn set_choice(&mut self, choice: Option<Choice<K>>) {
        match self {
            Committed::ListOnly(slot) => *slot = choice,
            Committed::ListOrText(slot) => *slot = choice.map_or(Stored::Empty, Stored::Choice),
        }
    }

    fn slot_that_takes_text(&mut self) -> Option<&mut Stored<K>> {
        match self {
            Committed::ListOnly(_) => None,
            Committed::ListOrText(slot) => Some(slot),
        }
    }

    fn under_the_same_rule<C: Collection<Key = K> + ?Sized>(
        &self,
        rows: &C,
        value: Value<K>,
    ) -> Result<Self, InvalidValue<K>> {
        let stored = match value {
            Value::Empty => Stored::Empty,
            Value::Option(key) => match rows
                .index_of(&key)
                .filter(|&i| nav::takes(Disabled::Focus, rows, i))
            {
                Some(index) => Stored::Choice(Choice {
                    label_when_chosen: rows.label(index).into_owned(),
                    key,
                }),
                None => return Err(InvalidValue::MissingOption(key)),
            },
            Value::Custom(text) => NonEmptyText::parse(&text).map_or(Stored::Empty, Stored::Text),
        };
        match (self, stored) {
            (Committed::ListOrText(_), stored) => Ok(Committed::ListOrText(stored)),
            (Committed::ListOnly(_), Stored::Empty) => Ok(Committed::ListOnly(None)),
            (Committed::ListOnly(_), Stored::Choice(choice)) => {
                Ok(Committed::ListOnly(Some(choice)))
            }
            (Committed::ListOnly(_), Stored::Text(_)) => Err(InvalidValue::CustomNotAllowed),
        }
    }
}

#[derive(Clone, Debug)]
enum Draft {
    Clean,
    Typed {
        query: String,
        completion: Option<String>,
    },
}

impl Draft {
    fn as_the_field_shows_it(&self) -> Option<String> {
        match self {
            Draft::Clean => None,
            Draft::Typed { query, completion } => {
                Some(query.clone() + completion.as_deref().unwrap_or_default())
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Highlight<K> {
    None,
    FirstEnabled,
    User(K),
}

#[derive(Clone, Debug)]
struct OneOpen<K> {
    session: Session,
    highlight: Highlight<K>,
    count_shown: Option<usize>,
    last_revealed: Option<(K, usize)>,
    may_lack_focus_for_one_poll: bool,
}

impl<K: Clone + Eq + Hash + Debug> OneOpen<K> {
    fn fresh(session: Session) -> Self {
        OneOpen {
            session,
            highlight: Highlight::None,
            count_shown: None,
            last_revealed: None,
            may_lack_focus_for_one_poll: false,
        }
    }

    fn settle_highlight(
        &mut self,
        view: &Presentation<K>,
        resting: Highlight<K>,
        query_changed: bool,
    ) -> bool {
        let before = view.resolve(&self.highlight);
        let users = matches!(self.highlight, Highlight::User(_));
        let (user_holds, user_lost) = (users && before.is_some(), users && before.is_none());
        if user_lost || (query_changed && !user_holds) {
            self.highlight = resting;
        }
        before != view.resolve(&self.highlight)
    }

    fn reveal_a_moved_highlight(
        &mut self,
        view: &Presentation<K>,
    ) -> Option<Effect<ListTarget<K>>> {
        let highlighted = view
            .resolve(&self.highlight)
            .map(|index| (view.key(index).clone(), index));
        let moved = highlighted != self.last_revealed;
        self.last_revealed = highlighted;
        let (key, _) = self.last_revealed.as_ref().filter(|_| moved)?;
        Some(Effect::Reveal {
            target: ListTarget::Item(key.clone()),
        })
    }

    fn show_count(&mut self, count: usize, reading: Reading) -> CountShown {
        match self.count_shown.replace(count) {
            None if matches!(reading, Reading::Typed { .. }) => CountShown::FirstForTypedText,
            None => CountShown::FirstUnasked,
            Some(before) if before != count => CountShown::Changed,
            Some(_) => CountShown::Same,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CountShown {
    FirstForTypedText,
    FirstUnasked,
    Changed,
    Same,
}

impl CountShown {
    fn is_said(self) -> bool {
        matches!(self, CountShown::FirstForTypedText | CountShown::Changed)
    }
}

fn count_announcement<T>(count: usize) -> Effect<T> {
    Effect::Announce(match NonZeroUsize::new(count) {
        Some(count) => Announcement::ResultCount(count),
        None => Announcement::NoResults,
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ClosedBy {
    Escape,
    AnythingElse,
}

#[derive(Clone, Copy, Debug)]
struct Pending {
    session: Session,
    kind: EditKind,
}

#[derive(Clone, Copy)]
enum Reading {
    SameQuery,
    NewQuery,
    Typed { kind: EditKind, field: Field },
}

/// An editable combobox's behavior state: the committed value, the draft and one open's
/// highlight. It stores keys and the chosen option's label, never rows: every method takes the
/// rows as they are now.
#[derive(Clone, Debug)]
pub struct Combobox<K> {
    committed: Committed<K>,
    draft: Draft,
    one_open: Option<OneOpen<K>>,
    pending: Option<Pending>,
    filter: Filter,
    inline: bool,
    auto_highlight: bool,
    disabled: bool,
}

#[derive(Clone, Debug)]
struct Listed<K> {
    source: usize,
    key: K,
    disabled: bool,
    kind: RowKind,
    matched: Vec<Range<usize>>,
}

/// The rows listed for the text as it stands, read off the rows once for one view or one input:
/// the options [`Filter`] keeps, in the app's order with the group headers and separators that
/// go with them, or ranked by [`Filter::Fuzzy`], and the parts of each label the text matched.
#[derive(Clone, Debug)]
pub struct Presentation<K> {
    listed: Vec<Listed<K>>,
    by_key: HashMap<K, usize>,
    open: bool,
    highlighted: Option<usize>,
    selected: Option<usize>,
}

impl<K: Clone + Eq + Hash + Debug> Presentation<K> {
    /// Whether the list was open when this was read.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// How many rows are listed, group headers and separators included. None while closed.
    pub fn len(&self) -> usize {
        self.listed.len()
    }

    /// Whether no row is listed, as while closed.
    pub fn is_empty(&self) -> bool {
        self.listed.is_empty()
    }

    /// The row of the app's collection that listed row `index` shows.
    pub fn source_index(&self, index: usize) -> usize {
        self.listed[index].source
    }

    /// The key of listed row `index`.
    pub fn key(&self, index: usize) -> &K {
        &self.listed[index].key
    }

    /// What listed row `index` is: an option, a group header or a separator.
    pub fn row_kind(&self, index: usize) -> RowKind {
        self.listed[index].kind
    }

    /// Whether listed row `index` is disabled. It is listed, but it can't be highlighted or
    /// chosen.
    pub fn disabled(&self, index: usize) -> bool {
        self.listed[index].disabled
    }

    /// The parts of listed row `index`'s label that the typed text matched, for the kit to
    /// mark: byte ranges in order on character boundaries, with neighbors joined.
    /// [`Filter::Contains`] marks the first place the text appears, ignoring case, and
    /// [`Filter::Fuzzy`] marks what [`fuzzy::ranges`] gives. Vercel marks the same for its
    /// `"contains"` and `"fuzzy"` filters, and nothing for a filter function or none, so
    /// [`Filter::Custom`] and [`Filter::Off`] mark nothing. Empty too for a group header and a
    /// separator, and while the text that filters is empty or only spaces.
    ///
    /// The ranges are found once per listed option each time the rows are read, at the cost of
    /// the filter's own match: O(text × label) characters.
    pub fn matched(&self, index: usize) -> &[Range<usize>] {
        &self.listed[index].matched
    }

    /// Where the row holding `key` is listed.
    pub fn index_of(&self, key: &K) -> Option<usize> {
        self.by_key.get(key).copied()
    }

    /// The highlighted option: never a disabled one, and none while nothing is highlighted.
    pub fn highlighted(&self) -> Option<usize> {
        self.highlighted
    }

    /// The option holding the committed value, when it is listed. True for a disabled one, and
    /// never a group header or a separator.
    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    fn options(&self) -> usize {
        let kinds = self.listed.iter().map(|row| row.kind);
        kinds.filter(|&kind| kind == RowKind::Choice).count()
    }

    fn enabled(&self, key: &K) -> Option<usize> {
        self.index_of(key).filter(|&index| self.takes(index))
    }

    fn takes(&self, index: usize) -> bool {
        let row = &self.listed[index];
        nav::takes_row(Disabled::Skip, row.kind, || row.disabled)
    }

    fn resolve(&self, highlight: &Highlight<K>) -> Option<usize> {
        match highlight {
            Highlight::None => None,
            Highlight::FirstEnabled => (0..self.len()).find(|&index| self.takes(index)),
            Highlight::User(key) => self.enabled(key),
        }
    }
}

struct Projected<'a, C: Collection + ?Sized> {
    rows: &'a C,
    view: &'a Presentation<C::Key>,
}

impl<C: Collection + ?Sized> Collection for Projected<'_, C> {
    type Key = C::Key;

    fn len(&self) -> usize {
        self.view.len()
    }

    fn key(&self, index: usize) -> Self::Key {
        self.view.key(index).clone()
    }

    fn label(&self, index: usize) -> Cow<'_, str> {
        self.rows.label(self.view.source_index(index))
    }

    fn disabled(&self, index: usize) -> bool {
        self.view.disabled(index)
    }

    fn row_kind(&self, index: usize) -> RowKind {
        self.view.listed[index].kind
    }

    fn index_of(&self, key: &Self::Key) -> Option<usize> {
        self.view.index_of(key)
    }
}

impl<K: Clone + Eq + Hash + Debug> Combobox<K> {
    /// A combobox holding `value`. A disabled option is a valid value; a key no option holds,
    /// and text when `config` allows none, are not. Empty custom text is no value.
    pub fn new<C: Collection<Key = K> + ?Sized>(
        rows: &C,
        value: Value<K>,
        config: Config,
    ) -> Result<Self, InvalidValue<K>> {
        let empty = match config.allow_custom_value {
            true => Committed::ListOrText(Stored::Empty),
            false => Committed::ListOnly(None),
        };
        Ok(Combobox {
            committed: empty.under_the_same_rule(rows, value)?,
            draft: Draft::Clean,
            one_open: None,
            pending: None,
            filter: config.filter,
            inline: config.inline,
            auto_highlight: config.auto_highlight,
            disabled: false,
        })
    }

    /// The editable combobox preset: the policy its [`Popup`] opens under.
    pub fn policy() -> PopupPolicy {
        PopupPolicy::preset(PopupKind::Combobox)
    }

    /// The committed value. Typing leaves it as it is until a choice or a close commits.
    pub fn value(&self) -> ValueRef<'_, K> {
        self.committed.value()
    }

    /// Whether the app disabled the combobox ([`Action::SetDisabled`]). It then takes no key
    /// and no other action, and its list stays closed.
    pub fn disabled(&self) -> bool {
        self.disabled
    }

    /// Whether typing completes the text inline ([`Config::inline`]).
    pub fn completes_inline(&self) -> bool {
        self.inline
    }

    /// The field's text as the user left it: what was typed, without a completion that was
    /// not accepted, else the committed value's text.
    pub fn query(&self) -> &str {
        match &self.draft {
            Draft::Clean => self.committed.text(),
            Draft::Typed { query, .. } => query,
        }
    }

    /// The text that filters the list: what was typed since the list last closed, a choice,
    /// a clear or a value the app set, and empty otherwise, so a reopened list shows every
    /// option. An app that filters its own rows ([`Filter::Off`]) filters by this.
    pub fn filter_query(&self) -> &str {
        match &self.draft {
            Draft::Clean => "",
            Draft::Typed { query, .. } => query,
        }
    }

    /// The listed options with the highlight and the committed value's option resolved.
    /// Empty while `popup` is closed.
    pub fn presentation<C: Collection<Key = K> + ?Sized>(
        &self,
        rows: &C,
        popup: &Popup,
    ) -> Presentation<K> {
        if !popup.is_open() {
            return Presentation {
                listed: Vec::new(),
                by_key: HashMap::new(),
                open: false,
                highlighted: None,
                selected: None,
            };
        }
        let mut view = self.scan(rows);
        view.open = true;
        let open = self.one_open.as_ref();
        view.highlighted = open.and_then(|open| view.resolve(&open.highlight));
        let chosen = self.committed.choice().and_then(|key| view.index_of(key));
        view.selected =
            chosen.filter(|&i| nav::takes(Disabled::Focus, &Projected { rows, view: &view }, i));
        view
    }

    /// Sets the value from the app, which is told of no change. A value the combobox can't
    /// hold is refused and nothing changes. What the user was typing is dropped, and an open
    /// list stays open.
    pub fn set_value<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &Popup,
        value: Value<K>,
    ) -> Result<Outcome<K>, InvalidValue<K>> {
        let next = self.committed.under_the_same_rule(rows, value)?;
        let before = self.value().to_value();
        self.committed = next;
        self.draft = Draft::Clean;
        self.pending = None;
        self.one_open = self
            .one_open
            .take()
            .filter(|open| open.session == popup.session());
        let mut out = Outcome::changed();
        if self.value() != before.as_ref() {
            out.value = ValueChange::Programmatic;
        }
        out.editor = Some(self.committed_write());
        Ok(out.then(self.read(rows, popup, Reading::NewQuery)))
    }

    /// One input. Every input but [`Input::Edited`] first settles a session the popup ended
    /// since the last one.
    pub fn apply<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        input: Input<'_, K>,
    ) -> Outcome<K> {
        match input {
            Input::Edited(edit) => self.edited(edit),
            Input::Synchronize(field) => self.synchronize(rows, popup, field),
            Input::Action(action) => {
                let settled = self.settle_ended(popup);
                settled.then(self.act(rows, popup, action))
            }
            Input::Key {
                press,
                composing,
                page,
            } => {
                let settled = self.settle_ended(popup);
                if composing || self.disabled {
                    return settled;
                }
                settled.then(self.key(rows, popup, &press, page))
            }
            Input::Hover(key) => {
                let settled = self.settle_ended(popup);
                settled.then(self.hover(rows, popup, key))
            }
        }
    }

    fn edited(&mut self, edit: ObservedEdit) -> Outcome<K> {
        let ObservedEdit {
            session,
            text,
            kind,
        } = edit;
        self.draft = Draft::Typed {
            query: text,
            completion: None,
        };
        self.pending = Some(Pending { session, kind });
        Outcome::changed()
    }

    fn synchronize<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        field: Field,
    ) -> Outcome<K> {
        let pending = self.pending.take();
        if self.ended(popup) {
            return self.finish(ClosedBy::AnythingElse);
        }
        let grace = self
            .one_open
            .as_mut()
            .is_some_and(|open| std::mem::take(&mut open.may_lack_focus_for_one_poll));
        let live = (field.active || grace) && !self.disabled;
        match (popup.is_open(), pending) {
            (true, _) if !live => {
                let reason = match self.disabled {
                    true => CloseReason::Disabled,
                    false => CloseReason::FocusOut,
                };
                self.close(popup, reason)
            }
            (true, Some(Pending { kind, .. })) => {
                self.read(rows, popup, Reading::Typed { kind, field })
            }
            (true, None) => self.read(rows, popup, Reading::SameQuery),
            (false, Some(Pending { session, kind })) if live && session == popup.session() => {
                let opened = self.open(popup, Opener::Input);
                opened.then(self.read(rows, popup, Reading::Typed { kind, field }))
            }
            (false, _) => self.finish(ClosedBy::AnythingElse),
        }
    }

    fn act<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        action: Action<K>,
    ) -> Outcome<K> {
        match action {
            Action::SetDisabled(disabled) => {
                let changed = self.disabled != disabled;
                self.disabled = disabled;
                let mut out = match disabled {
                    true => self.close(popup, CloseReason::Disabled),
                    false => Outcome::new(false),
                };
                out.changed |= changed;
                out.consumed()
            }
            _ if self.disabled => Outcome::new(false),
            Action::Open if popup.is_open() => Outcome::new(true),
            Action::Open => {
                let opened = self.open_and_focus(popup, Opener::Programmatic);
                opened.then(self.read(rows, popup, Reading::SameQuery))
            }
            Action::Toggle if popup.is_open() => self.close(popup, CloseReason::TriggerPress),
            Action::Toggle => {
                let opened = self.open_and_focus(popup, Opener::Press);
                opened.then(self.read(rows, popup, Reading::SameQuery))
            }
            Action::Close(reason) => self.close(popup, reason),
            Action::Choose(key) => {
                let view = self.presentation(rows, popup);
                match view.enabled(&key) {
                    Some(index) => self.choose(rows, popup, &view, index),
                    None => Outcome::new(false),
                }
            }
            Action::Clear => {
                let before = self.value().to_value();
                self.committed.set_choice(None);
                self.draft = Draft::Clean;
                self.pending = None;
                let mut out = Outcome::changed().consumed();
                if self.value() != before.as_ref() {
                    out.value = ValueChange::User;
                }
                out.editor = Some(self.committed_write());
                out.then(self.read(rows, popup, Reading::NewQuery))
            }
        }
    }

    fn key<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        press: &KeyPress<'_>,
        page: NonZeroUsize,
    ) -> Outcome<K> {
        const PLAIN: Mods = Mods::NONE;
        const ALT: Mods = Mods { alt: true, ..PLAIN };
        if press.mods.secondary {
            return Outcome::new(false);
        }
        let page = |direction| Navigation::Page {
            direction,
            stride: page,
        };
        if !popup.is_open() {
            let (by, to) = match (press.key, press.mods) {
                (KeyName::Down, PLAIN) => (OpeningKey::Down, Some(Navigation::First)),
                (KeyName::Up, PLAIN) => (OpeningKey::Up, Some(Navigation::Last)),
                (KeyName::Down, ALT) => (OpeningKey::AltDown, None),
                _ => return Outcome::new(false),
            };
            let opened = self.open(popup, Opener::Keyboard(by)).consumed();
            let opened = opened.then(self.read(rows, popup, Reading::SameQuery));
            return match to {
                Some(to) => opened.then(self.step(rows, popup, to)),
                None => opened,
            };
        }
        match (press.key, press.mods) {
            (KeyName::Down, PLAIN) => self.step(rows, popup, Navigation::Next),
            (KeyName::Up, PLAIN) => self.step(rows, popup, Navigation::Previous),
            (KeyName::PageDown, PLAIN) => self.step(rows, popup, page(Direction::Forward)),
            (KeyName::PageUp, PLAIN) => self.step(rows, popup, page(Direction::Backward)),
            (KeyName::Down, ALT) => Outcome::new(true),
            (KeyName::Up, ALT) => self.close(popup, CloseReason::Escape).consumed(),
            (KeyName::Escape, _) => self.close(popup, CloseReason::Escape).consumed(),
            (KeyName::Enter, _) => self.enter(rows, popup).consumed(),
            (KeyName::Tab, _) => {
                let mut out = self.close(popup, CloseReason::FocusOut);
                out.handled = false;
                out
            }
            (KeyName::Right | KeyName::End, PLAIN) => self.accept_completion(rows, popup),
            _ => Outcome::new(false),
        }
    }

    fn hover<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &Popup,
        key: K,
    ) -> Outcome<K> {
        let view = self.presentation(rows, popup);
        let (Some(index), Some(open)) = (view.enabled(&key), self.one_open.as_mut()) else {
            return Outcome::new(false);
        };
        let mut out = Outcome::new(true);
        out.changed = view.highlighted() != Some(index);
        open.last_revealed = Some((key.clone(), index));
        open.highlight = Highlight::User(key);
        out
    }

    fn step<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &Popup,
        to: Navigation<K>,
    ) -> Outcome<K> {
        let view = self.presentation(rows, popup);
        let from = view.highlighted();
        let listed = Projected { rows, view: &view };
        let target = Policy::COMBOBOX.land(&listed, from, &to);
        let mut out = Outcome::new(true);
        let (Some(index), Some(open)) = (target, self.one_open.as_mut()) else {
            return out;
        };
        let key = view.key(index).clone();
        out.changed = from != Some(index);
        out.effects.push(Effect::Reveal {
            target: ListTarget::Item(key.clone()),
        });
        open.last_revealed = Some((key.clone(), index));
        open.highlight = Highlight::User(key);
        out
    }

    fn enter<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
    ) -> Outcome<K> {
        let view = self.presentation(rows, popup);
        if let Some(index) = view.highlighted() {
            return self.choose(rows, popup, &view, index);
        }
        let Some(shown) = self.draft.as_the_field_shows_it() else {
            return Outcome::new(true);
        };
        let shown = shown.trim();
        let spelled = (0..view.len()).find(|&index| {
            view.takes(index) && same_label(&rows.label(view.source_index(index)), shown)
        });
        if let Some(index) = spelled {
            return self.choose(rows, popup, &view, index);
        }
        let Some(text) = NonEmptyText::parse(shown) else {
            return Outcome::new(true);
        };
        let before = self.value().to_value();
        let Some(slot) = self.committed.slot_that_takes_text() else {
            return Outcome::new(true);
        };
        *slot = Stored::Text(text);
        self.committed_and_closed(popup, before, CloseReason::Selection)
    }

    fn choose<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &mut Popup,
        view: &Presentation<K>,
        index: usize,
    ) -> Outcome<K> {
        let before = self.value().to_value();
        self.committed.set_choice(Some(Choice {
            key: view.key(index).clone(),
            label_when_chosen: rows.label(view.source_index(index)).into_owned(),
        }));
        self.committed_and_closed(popup, before, CloseReason::Selection)
    }

    fn committed_and_closed(
        &mut self,
        popup: &mut Popup,
        before: Value<K>,
        reason: CloseReason,
    ) -> Outcome<K> {
        self.draft = Draft::Clean;
        self.pending = None;
        self.one_open = None;
        let mut out = Outcome::changed().consumed();
        if self.value() != before.as_ref() {
            out.value = ValueChange::User;
        }
        out.editor = Some(self.committed_write());
        out.popup = popup.apply(popup::Input::Close(reason));
        out
    }

    fn accept_completion<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &Popup,
    ) -> Outcome<K> {
        let Draft::Typed {
            query,
            completion: completion @ Some(_),
        } = &mut self.draft
        else {
            return Outcome::new(false);
        };
        query.push_str(&completion.take().unwrap_or_default());
        let mut out = Outcome::changed().consumed();
        out.editor = Some(EditorWrite::Draft {
            typed: query.clone(),
            suffix: String::new(),
        });
        out.then(self.read(rows, popup, Reading::NewQuery))
    }

    fn open(&mut self, popup: &mut Popup, by: Opener) -> Outcome<K> {
        let mut out = Outcome::new(false);
        out.popup = popup.apply(popup::Input::Open(by));
        if out.popup.is_some() {
            self.one_open = Some(OneOpen::fresh(popup.session()));
            out.changed = true;
        }
        out
    }

    fn open_and_focus(&mut self, popup: &mut Popup, by: Opener) -> Outcome<K> {
        let mut out = self.open(popup, by).consumed();
        if let Some(open) = &mut self.one_open {
            open.may_lack_focus_for_one_poll = true;
        }
        out.effects.push(Effect::Focus {
            target: ListTarget::Owner,
            visible: false,
        });
        out
    }

    fn close(&mut self, popup: &mut Popup, reason: CloseReason) -> Outcome<K> {
        let Some(change) = popup.apply(popup::Input::Close(reason)) else {
            return Outcome::new(false);
        };
        let closed_by = match reason {
            CloseReason::Escape => ClosedBy::Escape,
            _ => ClosedBy::AnythingElse,
        };
        let mut out = self.finish(closed_by).consumed();
        out.popup = Some(change);
        out.changed = true;
        out
    }

    fn ended(&self, popup: &Popup) -> bool {
        self.one_open
            .as_ref()
            .is_some_and(|open| open.session != popup.session())
    }

    fn settle_ended(&mut self, popup: &Popup) -> Outcome<K> {
        match self.ended(popup) {
            true => self.finish(ClosedBy::AnythingElse),
            false => Outcome::new(false),
        }
    }

    fn finish(&mut self, closed_by: ClosedBy) -> Outcome<K> {
        self.one_open = None;
        self.pending = None;
        let draft = std::mem::replace(&mut self.draft, Draft::Clean);
        let left_in_the_field = match (closed_by, draft) {
            (_, Draft::Clean) => return Outcome::new(false),
            (ClosedBy::Escape, Draft::Typed { query, .. }) => query,
            (ClosedBy::AnythingElse, typed) => typed.as_the_field_shows_it().unwrap_or_default(),
        };
        let before = self.value().to_value();
        let kept = left_in_the_field.trim();
        if left_in_the_field.is_empty() {
            if closed_by != ClosedBy::Escape {
                self.committed.set_choice(None);
            }
        } else if kept != self.committed.text()
            && let Some(text) = NonEmptyText::parse(kept)
            && let Some(slot) = self.committed.slot_that_takes_text()
        {
            *slot = Stored::Text(text);
        }
        let mut out = Outcome::changed();
        if self.value() != before.as_ref() {
            out.value = ValueChange::User;
        }
        out.editor = Some(self.committed_write());
        out
    }

    fn committed_write(&self) -> EditorWrite {
        EditorWrite::Committed(self.committed.text().to_owned())
    }

    fn read<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &Popup,
        reading: Reading,
    ) -> Outcome<K> {
        let mut out = Outcome::new(false);
        if !popup.is_open() {
            return out;
        }
        let view = self.scan(rows);
        let query_changed = !matches!(reading, Reading::SameQuery);
        out.editor = self.complete_inline(rows, &view, reading);
        let resting = self.resting_highlight(query_changed);
        let open = self
            .one_open
            .get_or_insert_with(|| OneOpen::fresh(popup.session()));
        let highlight_moved = open.settle_highlight(&view, resting, query_changed);
        out.effects.extend(open.reveal_a_moved_highlight(&view));
        let options = view.options();
        let count = open.show_count(options, reading);
        if count.is_said() {
            out.effects.push(count_announcement(options));
        }
        out.changed = query_changed || count == CountShown::Changed || highlight_moved;
        out
    }

    fn resting_highlight(&self, query_changed: bool) -> Highlight<K> {
        let filtering = !self.filter_query().is_empty();
        match self.auto_highlight && filtering && query_changed {
            true => Highlight::FirstEnabled,
            false => Highlight::None,
        }
    }

    fn complete_inline<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        view: &Presentation<K>,
        reading: Reading,
    ) -> Option<EditorWrite> {
        let Reading::Typed {
            kind: EditKind::Insertion,
            field,
        } = reading
        else {
            return None;
        };
        let Draft::Typed { query, completion } = &mut self.draft else {
            return None;
        };
        if !self.inline || field.caret != Some(query.len()) || field.composing {
            return None;
        }
        let suffix = (0..view.len())
            .filter(|&index| view.takes(index))
            .find_map(|index| completion_suffix(&rows.label(view.source_index(index)), query))?;
        if suffix.is_empty() {
            *completion = None;
            return None;
        }
        *completion = Some(suffix.clone());
        Some(EditorWrite::Draft {
            typed: query.clone(),
            suffix,
        })
    }

    fn scan<C: Collection<Key = K> + ?Sized>(&self, rows: &C) -> Presentation<K> {
        let query = self.filter_query();
        let row = |source, matched| Listed {
            source,
            key: rows.key(source),
            disabled: rows.disabled(source),
            kind: rows.row_kind(source),
            matched,
        };
        let listed: Vec<Listed<K>> = match self.filter.filters(query) {
            false => (0..rows.len())
                .map(|source| row(source, Vec::new()))
                .collect(),
            true => {
                let marks = |source| self.filter.marks(&rows.label(source), query);
                let mut listed = Vec::new();
                for entry in listed_entries(rows, self.filter, query) {
                    listed.extend(entry.separator.map(|source| row(source, Vec::new())));
                    match entry.rows {
                        EntryRows::OptionInNoGroup(source) => {
                            listed.push(row(source, marks(source)));
                        }
                        EntryRows::Group { header, options } => {
                            listed.push(row(header, Vec::new()));
                            let options = options.into_iter();
                            listed.extend(options.map(|source| row(source, marks(source))));
                        }
                    }
                }
                listed
            }
        };
        let by_key = listed
            .iter()
            .enumerate()
            .map(|(index, row)| (row.key.clone(), index))
            .collect();
        Presentation {
            listed,
            by_key,
            open: false,
            highlighted: None,
            selected: None,
        }
    }
}

struct Entry {
    best: f64,
    separator: Option<usize>,
    rows: EntryRows,
}

enum EntryRows {
    OptionInNoGroup(usize),
    Group { header: usize, options: Vec<usize> },
}

#[derive(Default)]
struct Entries {
    kept: Vec<Entry>,
    separator_awaiting_entry: Option<usize>,
}

impl Entries {
    fn keep(&mut self, best: f64, rows: EntryRows) {
        let separator = self.separator_awaiting_entry.take();
        let separator = separator.filter(|_| !self.kept.is_empty());
        self.kept.push(Entry {
            best,
            separator,
            rows,
        });
    }

    fn keep_group(&mut self, header: usize, mut options: Vec<(f64, usize)>) {
        options.sort_by(|a, b| b.0.total_cmp(&a.0));
        let Some(&(best, _)) = options.first() else {
            return;
        };
        let options = options.into_iter().map(|(_, source)| source).collect();
        self.keep(best, EntryRows::Group { header, options });
    }
}

fn an_entry_beats_the_one_before(entries: &[Entry]) -> bool {
    entries.windows(2).any(|pair| pair[1].best > pair[0].best)
}

fn listed_entries<C: Collection + ?Sized>(rows: &C, filter: Filter, query: &str) -> Vec<Entry> {
    let folded = fold(query.trim());
    let mut entries = Entries::default();
    let mut group: Option<(usize, Vec<(f64, usize)>)> = None;
    for source in 0..rows.len() {
        let kind = rows.row_kind(source);
        if kind != RowKind::Choice
            && let Some((header, options)) = group.take()
        {
            entries.keep_group(header, options);
        }
        match kind {
            RowKind::Separator => entries.separator_awaiting_entry = Some(source),
            RowKind::GroupHeader => group = Some((source, Vec::new())),
            RowKind::Choice => {
                let Some(score) = filter.score(&rows.label(source), query, &folded) else {
                    continue;
                };
                match &mut group {
                    Some((_, options)) => options.push((score, source)),
                    None => entries.keep(score, EntryRows::OptionInNoGroup(source)),
                }
            }
        }
    }
    if let Some((header, options)) = group {
        entries.keep_group(header, options);
    }
    let mut entries = entries.kept;
    if an_entry_beats_the_one_before(&entries) {
        entries.iter_mut().for_each(|entry| entry.separator = None);
        let in_a_group = |entry: &Entry| matches!(entry.rows, EntryRows::Group { .. });
        entries.sort_by(|a, b| {
            let grouped = in_a_group(a).cmp(&in_a_group(b));
            grouped.then(b.best.total_cmp(&a.best))
        });
    }
    entries
}

impl Filter {
    fn filters(self, query: &str) -> bool {
        match self {
            Filter::Contains | Filter::Custom(_) => !query.is_empty(),
            Filter::Fuzzy => !query.trim().is_empty(),
            Filter::Off => false,
        }
    }

    fn score(self, label: &str, query: &str, folded: &str) -> Option<f64> {
        match self {
            Filter::Contains => fold(label).contains(folded).then_some(1.0),
            Filter::Custom(matches) => matches(label, query).then_some(1.0),
            Filter::Fuzzy => fuzzy::score(label, query),
            Filter::Off => Some(1.0),
        }
    }

    fn marks(self, label: &str, query: &str) -> Vec<Range<usize>> {
        match self {
            Filter::Contains => fuzzy::contained(label, query),
            Filter::Fuzzy => fuzzy::ranges(label, query),
            Filter::Custom(_) | Filter::Off => Vec::new(),
        }
    }
}

fn fold(text: &str) -> String {
    text.chars().flat_map(char::to_lowercase).collect()
}

fn same_label(label: &str, typed: &str) -> bool {
    !typed.is_empty() && fold(label.trim()) == fold(typed)
}

/// `typed` must end where a character of `label` ends: a character whose lowercase form is
/// several (`İ`) is matched whole or not at all, so the rest always starts on a character of
/// `label`.
fn completion_suffix(label: &str, typed: &str) -> Option<String> {
    let mut typed = typed.chars().flat_map(char::to_lowercase).peekable();
    typed.peek()?;
    let mut rest = label.char_indices();
    let at = loop {
        if typed.peek().is_none() {
            break rest.next().map_or(label.len(), |(at, _)| at);
        }
        let (_, c) = rest.next()?;
        if !c.to_lowercase().all(|lower| typed.next() == Some(lower)) {
            return None;
        }
    };
    Some(label[at..].to_owned())
}
