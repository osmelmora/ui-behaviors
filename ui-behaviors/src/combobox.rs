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
//!
//! # Multiple values
//!
//! [`Combobox::multiple`] holds any number of values, as vercel's combobox with `multiple` does.
//! Choosing an option toggles it: a press, Enter on the highlighted option, or Enter on text that
//! spells an option's label. A new value goes at the end of the values, and a toggled one leaves
//! its place, so the values keep the order the user chose them in. The list stays open with the
//! highlight where it was, as vercel's does, so a press on another option leaves Enter on the
//! highlighted one. The typed text empties, so the list shows every option again. Every close
//! empties the text and keeps the values. A disabled option can't be toggled, and when it holds a
//! value it still reads as selected. [`Combobox::set_values`] sets the values in the app's order.
//! No values is the empty value, and a form's value is the values' keys in order
//! ([`Combobox::values`]).
//!
//! The kit shows each value as a chip beside the field, in the values' order, named by
//! [`Combobox::labels`]. Backspace in the empty field removes the last value
//! ([`Input::Key`]). The keys on the chips are [`Input::ChipKey`]. The arrow toward the chips
//! (Left, or Right right to left), with the caret at the start of the field, goes to the last
//! chip. On a chip, that arrow goes to the chip before it and stops at the first. The other arrow
//! goes to the chip after it, and from the last chip back to the field. Escape goes back to the
//! field. Backspace and Delete remove the chip's value and go to the chip before it, else the
//! chip after it, else the field. A chip's remove button removes its value and focuses the field
//! ([`Action::Remove`]). A chip removes its value whatever its row is now, a disabled one's too.
//! A removal leaves nothing in the tree to read, so each one is said by the value's label
//! ([`Effect::Removed`]), as vercel's "Pear removed".
//!
//! With a maximum ([`Combobox::max_values`]), once the combobox holds that many values each
//! option that holds none reads as disabled and choosing it adds nothing
//! ([`Presentation::blocked`]). The arrows and the pointer still reach it. [`Action::ToggleAll`]
//! adds every enabled option listed for the typed text, or removes them when each one holds a
//! value. It adds nothing when the new values would pass the maximum. [`Combobox::coverage`]
//! says whether a select-all control reads checked, mixed or unchecked.
//!
//! A value's label is that of the row holding it now, whether the filter lists that row or not.
//! When the app's rows hold it no more, as after a load or the app's own filter, the label is the
//! one its row had the last time the combobox read the rows with that row there.
//!
//! Differences from vercel's combobox at `35162ea`:
//!
//! - A multiple combobox takes no typed text as a value. Vercel's with `allowCustomValue` adds
//!   the text on Enter, a value no item holds.
//! - Vercel's `keepQuery`, which keeps the typed text after a toggle and a close, isn't ported.
//! - Labels are cached for the values only, as the multiple select caches them. Vercel's list
//!   remembers the label of every item that ever mounted.
//! - Vercel's select-all option is a row of the list, and one may cover a group. Here the app's
//!   control sends [`Action::ToggleAll`], which covers every option listed.
//! - Vercel collapses the chips that don't fit into a "+N more" part, measured in the page. Here
//!   the kit lays the chips out, and nothing is measured.
//!
//! # Free text
//!
//! [`Combobox::free_text`] makes the field's text the value, as vercel's autocomplete does: a
//! search box that suggests. Every edit changes the value ([`Value::Custom`], or [`Value::Empty`]
//! once the field is empty), and the outcome says [`ValueChange::User`]. The text keeps its
//! spaces, and no close trims it or puts it back: emptied text stays empty through Escape. A
//! choice, by a press or by Enter on the highlighted option, fills the field with the option's
//! label and closes the list. The value is then that option ([`Value::Option`]) until the next
//! edit. Text that spells an option's label stays text. Enter with nothing highlighted closes the
//! list and is no input of the combobox's ([`Outcome::handled`] is false), so the host submits
//! the text. A held Enter's repeats are the combobox's, so the text is submitted once. While loaded rows answer earlier text ([`Collection::is_stale`]), none is
//! highlighted on its own, so Enter then submits the text too. A reopened list lists what the text matches ([`Combobox::filter_query`]), and a
//! chosen option reads selected in it. An inline completion is no part of the value until Right
//! or End accepts it, or a close other than Escape does. Escape drops it. A value the app sets
//! replaces the text, what the user typed too ([`Combobox::set_value`]).
//!
//! Differences from vercel's autocomplete at `21c25165`:
//!
//! - While an inline completion shows, the value is what was typed. Vercel's value holds the
//!   completion too.
//! - Inline completion highlights nothing on its own: [`Config::auto_highlight`] does, and it
//!   highlights the first enabled option listed. Vercel's inline completion also turns on
//!   automatic highlighting, and prefers the option the completion came from.
//! - A chosen option's value is [`Value::Option`], so the app knows which one. Vercel's value is
//!   the label, and its `onValueChange` names the item. For vercel's `submitOnSelect`, the app
//!   submits when it hears [`Value::Option`], which it hears only when the value changes:
//!   choosing the option the value already holds submits nothing. Vercel's submits on every
//!   choice.
//! - A chosen option reads selected when the list reopens. In vercel's, the highlighted option
//!   reads selected.
//! - Not ported: the arrows filling in the text with `inlineComplete`, `openOnFocus`,
//!   `emptyItems` and the sheet.

use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt::{self, Debug};
use std::hash::Hash;
use std::num::NonZeroUsize;
use std::ops::Range;

use crate::async_options::javascript_trim;
use crate::fuzzy;
use crate::many::{Many, Write};
use crate::nav::{self, Disabled, Policy};
use crate::popup::{
    self, Change, CloseReason, Opener, OpeningKey, Popup, PopupKind, PopupPolicy, Session,
};
pub use crate::select::ValueChange;
use crate::{
    Announcement, Collection, Coverage, Direction, Effect, KeyName, KeyPress, LayoutDirection,
    ListTarget, Mods, Navigation, RowKind,
};

/// A combobox's value, as the app sets and receives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value<K> {
    /// No value. The field shows no text for it.
    Empty,
    /// The option holding this key.
    Option(K),
    /// Text that is no option's, for a combobox that allows it. In a
    /// [free-text](Combobox::free_text) combobox, any text the user left in the field, one that
    /// spells an option's label too.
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
    /// Text that is no option's, or any text in a [free-text](Combobox::free_text) combobox.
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
/// whatever the filter, and a close, a choice and a clear each start that over. A value the app
/// sets leaves the typed text filtering.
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
    /// completion shown after it is part of that text, unless Escape closed the list. A
    /// [multiple](Combobox::multiple) combobox takes its values from the list only and doesn't
    /// read it, nor does a [free-text](Combobox::free_text) one, whose text is always its value.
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
    /// A press on the remove button of the chip of a multiple combobox's value with this key.
    /// The value goes whatever its row is now, and focus goes to the field.
    Remove(K),
    /// A press on a select-all control in a multiple combobox's list. Every enabled option
    /// listed for the typed text then holds a value, or, when every one already did, none does.
    /// New values go at the end, in the order listed. Nothing changes when the new values would
    /// pass [`Combobox::max_values`].
    ToggleAll,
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
    /// It holds keyboard focus in a window that is active. In a multiple combobox, focus on one
    /// of its chips counts too, so the list stays open while the user moves between them.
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
    /// A key on a multiple combobox's chips. The arrows move between the chips and back to the
    /// field, Backspace and Delete remove the chip's value, and Escape goes back to the field.
    ChipKey {
        /// The value whose chip has focus. `None` is the field with its caret at the start of
        /// its text and no text selected, where the arrow toward the chips goes to the last
        /// one.
        chip: Option<K>,
        /// The key and its modifiers.
        press: KeyPress<'a>,
        /// Which arrow points toward the start of the chips: Left, or Right right to left.
        direction: LayoutDirection,
    },
    /// Records the text and nothing else, so the app can filter its own rows for
    /// [`Combobox::filter_query`] before they are read. Always followed by
    /// [`Input::Synchronize`]. In a [free-text](Combobox::free_text) combobox the text is the
    /// value too, so the outcome says [`ValueChange::User`] when it changed.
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
    /// count of listed options to announce. No count is announced while the text that filters
    /// is empty or only spaces ([`javascript_trim`]), as vercel's announcer says none for an
    /// empty field. In a multiple combobox also focus for a value's chip ([`ListTarget::Item`],
    /// which an option never takes), and a value the user removed.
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
    FreeText(Stored<K>),
    Many(Many<K>),
}

impl<K: Clone + Eq + Hash + Debug> Committed<K> {
    fn value(&self) -> ValueRef<'_, K> {
        match self {
            Committed::ListOnly(None) | Committed::Many(_) => ValueRef::Empty,
            Committed::ListOrText(stored) | Committed::FreeText(stored) => match stored {
                Stored::Empty => ValueRef::Empty,
                Stored::Choice(choice) => ValueRef::Option(&choice.key),
                Stored::Text(text) => ValueRef::Custom(&text.0),
            },
            Committed::ListOnly(Some(choice)) => ValueRef::Option(&choice.key),
        }
    }

    fn text(&self) -> &str {
        match self {
            Committed::ListOnly(None) | Committed::Many(_) => "",
            Committed::ListOrText(stored) | Committed::FreeText(stored) => match stored {
                Stored::Empty => "",
                Stored::Choice(choice) => &choice.label_when_chosen,
                Stored::Text(text) => &text.0,
            },
            Committed::ListOnly(Some(choice)) => &choice.label_when_chosen,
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
            Committed::ListOrText(slot) | Committed::FreeText(slot) => {
                *slot = choice.map_or(Stored::Empty, Stored::Choice)
            }
            Committed::Many(many) => {
                let _ = many.replace(choice.map(|choice| choice.key));
            }
        }
    }

    fn slot_that_takes_text(&mut self) -> Option<&mut Stored<K>> {
        match self {
            Committed::ListOnly(_) | Committed::Many(_) => None,
            Committed::ListOrText(slot) | Committed::FreeText(slot) => Some(slot),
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
            (Committed::Many(_), _) => unreachable!("a multiple combobox sets its values in place"),
            (Committed::ListOrText(_), stored) => Ok(Committed::ListOrText(stored)),
            (Committed::FreeText(_), stored) => Ok(Committed::FreeText(stored)),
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
    fn is_said(self, filter_query: &str) -> bool {
        let shown = matches!(self, CountShown::FirstForTypedText | CountShown::Changed);
        shown && !javascript_trim(filter_query).is_empty()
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
    selected: bool,
    blocked: bool,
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
    /// A free-text combobox's rows answer earlier text ([`Collection::is_stale`]).
    highlights_nothing_on_its_own: bool,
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

    /// Keeps the listed rows whose index `keep` holds.
    pub(crate) fn retain(&mut self, mut keep: impl FnMut(usize) -> bool) {
        let mut index = 0;
        self.listed.retain(|_| {
            index += 1;
            keep(index - 1)
        });
        let keys = self.listed.iter().enumerate();
        self.by_key = keys.map(|(index, row)| (row.key.clone(), index)).collect();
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
    /// never a group header or a separator. `None` in a multiple combobox, whose options
    /// [`Presentation::is_selected`] reads one by one. In a [command](crate::command), the
    /// highlighted command.
    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    /// Whether listed row `index` holds a value: the committed value's option, or one of a
    /// multiple combobox's values. True for a disabled one too, and never for a group header or
    /// a separator. In a [command](crate::command), true for the highlighted command only.
    pub fn is_selected(&self, index: usize) -> bool {
        self.listed[index].selected
    }

    /// Whether listed option `index` holds no value of a multiple combobox that holds
    /// [`Combobox::max_values`], so choosing it adds nothing. It reads as disabled, and the
    /// highlight and the pointer still reach it, as vercel's `maxSelected` leaves it.
    pub fn blocked(&self, index: usize) -> bool {
        self.listed[index].blocked
    }

    pub(crate) fn options(&self) -> usize {
        let kinds = self.listed.iter().map(|row| row.kind);
        kinds.filter(|&kind| kind == RowKind::Choice).count()
    }

    fn enabled(&self, key: &K) -> Option<usize> {
        self.index_of(key).filter(|&index| self.takes(index))
    }

    pub(crate) fn takes(&self, index: usize) -> bool {
        let row = &self.listed[index];
        nav::takes_row(Disabled::Skip, row.kind, || row.disabled)
    }

    pub(crate) fn open_highlighting_and_selecting(&mut self, index: Option<usize>) {
        self.open = true;
        self.highlighted = index;
        self.selected = index;
        if let Some(index) = index {
            self.listed[index].selected = true;
        }
    }

    fn resolve(&self, highlight: &Highlight<K>) -> Option<usize> {
        match highlight {
            Highlight::None => None,
            Highlight::FirstEnabled if self.highlights_nothing_on_its_own => None,
            Highlight::FirstEnabled => (0..self.len()).find(|&index| self.takes(index)),
            Highlight::User(key) => self.enabled(key),
        }
    }
}

pub(crate) struct Projected<'a, C: Collection + ?Sized> {
    pub(crate) rows: &'a C,
    pub(crate) view: &'a Presentation<C::Key>,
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

    /// A combobox holding any number of values, these at the start, in this order, as vercel's
    /// with `multiple`. Any key is accepted, a disabled or absent row's too, and a key given
    /// twice counts at its first place. With `max`, a choice adds no value past that many, as
    /// vercel's `maxSelected`. The module docs say how it behaves.
    pub fn multiple<C: Collection<Key = K> + ?Sized>(
        rows: &C,
        values: impl IntoIterator<Item = K>,
        max: Option<usize>,
        config: Config,
    ) -> Self {
        let mut many = Many::new(values, max);
        many.store_row_labels(rows);
        Combobox {
            committed: Committed::Many(many),
            draft: Draft::Clean,
            one_open: None,
            pending: None,
            filter: config.filter,
            inline: config.inline,
            auto_highlight: config.auto_highlight,
            disabled: false,
        }
    }

    /// A combobox whose value is the text in its field, `text` at the start, as vercel's
    /// autocomplete: what the user types is the value on every edit, and an option only fills it
    /// in. `config.allow_custom_value` is not read, as in [`Combobox::multiple`]. The module docs
    /// say how it behaves.
    pub fn free_text(text: impl Into<String>, config: Config) -> Self {
        let text = NonEmptyText::parse(&text.into());
        Combobox {
            committed: Committed::FreeText(text.map_or(Stored::Empty, Stored::Text)),
            draft: Draft::Clean,
            one_open: None,
            pending: None,
            filter: config.filter,
            inline: config.inline,
            auto_highlight: config.auto_highlight,
            disabled: false,
        }
    }

    /// Whether the field's text is the value ([`Combobox::free_text`]).
    pub fn takes_free_text(&self) -> bool {
        matches!(self.committed, Committed::FreeText(_))
    }

    /// Whether the combobox holds any number of values ([`Combobox::multiple`]).
    pub fn is_multiple(&self) -> bool {
        matches!(self.committed, Committed::Many(_))
    }

    /// How many values a multiple combobox holds at most. `None` without a maximum, and in a
    /// single combobox.
    pub fn max_values(&self) -> Option<usize> {
        match &self.committed {
            Committed::Many(many) => many.max(),
            _ => None,
        }
    }

    /// The committed values, whatever their rows are now. A single combobox has its option's
    /// key or nothing, and a multiple combobox gives its values in the order chosen: what a form
    /// submits, one entry per key.
    pub fn values(&self) -> impl Iterator<Item = &K> {
        let (one, many) = match &self.committed {
            Committed::Many(many) => (None, Some(many.keys())),
            committed => (committed.choice(), None),
        };
        one.into_iter().chain(many.into_iter().flatten())
    }

    /// Each value of [`Combobox::values`] with its label, in the same order, for the chips.
    /// In a multiple combobox the label is that of the row holding the value now, a disabled
    /// one too, whether the filter lists it or not. When no row holds it, it is the label its
    /// row had the last time the combobox read the rows with that row there: when it was made,
    /// while its list was open, or when its values changed. `None` before any such time. A
    /// single combobox gives its option's label when it was chosen.
    ///
    /// A multiple combobox reads each row's kind and key once: O(rows + values).
    pub fn labels<'a, C: Collection<Key = K> + ?Sized>(
        &'a self,
        rows: &'a C,
    ) -> Vec<(&'a K, Option<Cow<'a, str>>)> {
        match &self.committed {
            Committed::Many(many) => many.labels(rows),
            Committed::ListOnly(Some(choice))
            | Committed::ListOrText(Stored::Choice(choice))
            | Committed::FreeText(Stored::Choice(choice)) => {
                vec![(&choice.key, Some(Cow::Borrowed(&choice.label_when_chosen)))]
            }
            Committed::ListOnly(None) | Committed::ListOrText(_) | Committed::FreeText(_) => {
                Vec::new()
            }
        }
    }

    /// How many of the enabled options listed for the typed text hold a value, for the checked,
    /// mixed or unchecked state of a select-all control. Values whose rows are disabled, not
    /// listed or gone count for nothing. `None` in a single combobox. O(rows).
    pub fn coverage<C: Collection<Key = K> + ?Sized>(
        &self,
        rows: &C,
        popup: &Popup,
    ) -> Option<Coverage> {
        let Committed::Many(many) = &self.committed else {
            return None;
        };
        let view = self.presentation(rows, popup);
        Some(many.coverage(&Projected { rows, view: &view }))
    }

    /// The editable combobox preset: the policy its [`Popup`] opens under.
    pub fn policy() -> PopupPolicy {
        PopupPolicy::preset(PopupKind::Combobox)
    }

    /// The committed value. Typing leaves it as it is until a choice or a close commits, except
    /// in a [free-text](Combobox::free_text) combobox, whose value is the text the user left,
    /// without a completion only shown. [`ValueRef::Empty`] in a multiple combobox, whose values
    /// [`Combobox::values`] reads.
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

    /// The text that filters the list: what was typed since the list last closed, a choice or
    /// a clear, and empty otherwise, so a reopened list shows every option. In a
    /// [free-text](Combobox::free_text) combobox, the field's text, so a reopened list shows what
    /// it matches. An app that filters its own rows ([`Filter::Off`]) filters by this.
    pub fn filter_query(&self) -> &str {
        match (&self.draft, &self.committed) {
            (Draft::Typed { query, .. }, _) => query,
            (Draft::Clean, Committed::FreeText(_)) => self.committed.text(),
            (Draft::Clean, _) => "",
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
                highlights_nothing_on_its_own: false,
            };
        }
        let mut view = self.scan(rows);
        view.open = true;
        let open = self.one_open.as_ref();
        view.highlighted = open.and_then(|open| view.resolve(&open.highlight));
        let chosen = self.committed.choice().and_then(|key| view.index_of(key));
        view.selected =
            chosen.filter(|&i| nav::takes(Disabled::Focus, &Projected { rows, view: &view }, i));
        if let Some(index) = view.selected {
            view.listed[index].selected = true;
        }
        if let Committed::Many(many) = &self.committed {
            let options = view.listed.iter_mut();
            for row in options.filter(|row| row.kind == RowKind::Choice) {
                row.selected = many.contains(&row.key);
                row.blocked = many.blocks(&row.key);
            }
        }
        view
    }

    /// Settles a close that ended the popup since the last input, as every input but
    /// [`Input::Edited`] does first: the close keeps or puts back the text the user left, as it
    /// would have had this machine seen it. The outcome says [`ValueChange::User`] when that
    /// changed the value. A host calls it before [`Combobox::set_value`] or
    /// [`Combobox::set_values`] to tell the app of that change.
    pub fn settle(&mut self, popup: &Popup) -> Outcome<K> {
        self.settle_ended(popup)
    }

    /// Sets the value from the app, which is told of no change. A value the combobox can't
    /// hold is refused and nothing changes. The text follows vercel's controlled `value`: what
    /// the user is typing stays in the field and keeps filtering the list, and only a field
    /// holding no user edit shows the new value's text. An open list stays open.
    ///
    /// A close that ended the popup since the last input is settled first, as
    /// [`Combobox::settle`] settles it. That close's commit is the user's change, as vercel's
    /// `onValueChange` hears it, but this outcome never says [`ValueChange::User`]: it says
    /// [`ValueChange::Programmatic`] when the value set changes the value. A host calls
    /// [`Combobox::settle`] first and tells the app of that close's commit, and never of the
    /// value set.
    ///
    /// A multiple combobox then holds this option alone, or no value, as
    /// [`Combobox::set_values`] holds them. Any key is accepted there, as its values outlive
    /// their rows, and text is refused.
    ///
    /// In a [free-text](Combobox::free_text) combobox the text is the value, so a new value's
    /// text replaces what the user typed and filters the list, as vercel's controlled `value`
    /// does in its autocomplete. The same value again changes nothing, a completion shown
    /// included.
    pub fn set_value<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &Popup,
        value: Value<K>,
    ) -> Result<Outcome<K>, InvalidValue<K>> {
        if self.is_multiple() {
            let key = match value {
                Value::Empty => None,
                Value::Option(key) => Some(key),
                Value::Custom(_) => return Err(InvalidValue::CustomNotAllowed),
            };
            return self.set_values(rows, popup, key);
        }
        let next = self.committed.under_the_same_rule(rows, value)?;
        let settled = self.settle_unheard(popup);
        let free_text = self.takes_free_text();
        if free_text && next.value() == self.value() {
            return Ok(settled);
        }
        let before = self.value().to_value();
        self.committed = next;
        let mut set = Outcome::changed();
        if self.value() != before.as_ref() {
            set.value = ValueChange::Programmatic;
        }
        if free_text {
            self.draft = Draft::Clean;
            set.editor = Some(self.committed_write());
            return Ok(settled
                .then(set)
                .then(self.read(rows, popup, Reading::NewQuery)));
        }
        Ok(settled.then(set).then(self.shown_once_set(rows, popup)))
    }

    /// Sets a multiple combobox's values from the app, in this order, which is told of no
    /// change. Any key is accepted, a disabled or absent row's too, and a key given twice counts
    /// at its first place. Past [`Combobox::max_values`] too: the maximum holds the user's
    /// choices only. The text and the list follow the rule of [`Combobox::set_value`]: what the
    /// user is typing stays, and an empty field stays empty. A close that ended the popup is
    /// settled first, as [`Combobox::set_value`] settles it, and the outcome never says
    /// [`ValueChange::User`].
    ///
    /// A single combobox takes the first key, or no value, as [`Combobox::set_value`] does.
    pub fn set_values<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &Popup,
        values: impl IntoIterator<Item = K>,
    ) -> Result<Outcome<K>, InvalidValue<K>> {
        if !self.is_multiple() {
            let value = values
                .into_iter()
                .next()
                .map_or(Value::Empty, Value::Option);
            return self.set_value(rows, popup, value);
        }
        let settled = self.settle_unheard(popup);
        let mut set = Outcome::new(false);
        if let Committed::Many(many) = &mut self.committed
            && many.set(rows, values) == Write::Changed
        {
            set.changed = true;
            set.value = ValueChange::Programmatic;
        }
        Ok(settled.then(set).then(self.shown_once_set(rows, popup)))
    }

    fn shown_once_set<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &Popup,
    ) -> Outcome<K> {
        let mut out = self.read(rows, popup, Reading::SameQuery);
        if let (Draft::Clean, false) = (&self.draft, self.is_multiple()) {
            out.editor = Some(self.committed_write());
        }
        out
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
            Input::ChipKey {
                chip,
                press,
                direction,
            } => {
                let settled = self.settle_ended(popup);
                if self.disabled {
                    return settled;
                }
                settled.then(self.chip_key(rows, chip, &press, direction))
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
        let mut out = Outcome::changed();
        out.value = self.typed_text_is_the_value();
        out
    }

    /// In a free-text combobox, the text the user typed is the value: a completion they
    /// accepted is part of it, and one only shown is not.
    fn typed_text_is_the_value(&mut self) -> ValueChange {
        let (Committed::FreeText(_), Draft::Typed { query, .. }) = (&self.committed, &self.draft)
        else {
            return ValueChange::None;
        };
        let typed = NonEmptyText::parse(query).map_or(Stored::Empty, Stored::Text);
        let before = self.value().to_value();
        self.committed = Committed::FreeText(typed);
        match self.value() != before.as_ref() {
            true => ValueChange::User,
            false => ValueChange::None,
        }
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
                let before = (self.value().to_value(), self.values().count());
                self.committed.set_choice(None);
                self.draft = Draft::Clean;
                self.pending = None;
                let mut out = Outcome::changed().consumed();
                if (self.value().to_value(), self.values().count()) != before {
                    out.value = ValueChange::User;
                }
                out.editor = Some(self.committed_write());
                out.then(self.read(rows, popup, Reading::NewQuery))
            }
            Action::Remove(key) => {
                let focus = Effect::Focus {
                    target: ListTarget::Owner,
                    visible: false,
                };
                self.remove(rows, &key, Some(focus))
            }
            Action::ToggleAll if !self.is_multiple() => Outcome::new(false),
            Action::ToggleAll => {
                let view = self.presentation(rows, popup);
                let Committed::Many(many) = &mut self.committed else {
                    return Outcome::new(false);
                };
                let mut out = Outcome::new(true);
                if many.toggle_all(&Projected { rows, view: &view }) == Write::Changed {
                    out.changed = true;
                    out.value = ValueChange::User;
                }
                out
            }
        }
    }

    fn chip_key<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        chip: Option<K>,
        press: &KeyPress<'_>,
        direction: LayoutDirection,
    ) -> Outcome<K> {
        let Committed::Many(many) = &self.committed else {
            return Outcome::new(false);
        };
        let toward_start = match (press.key, direction) {
            (KeyName::Left, LayoutDirection::LeftToRight)
            | (KeyName::Right, LayoutDirection::RightToLeft) => Some(true),
            (KeyName::Left | KeyName::Right, _) => Some(false),
            _ => None,
        };
        let focus = |target| {
            let mut out = Outcome::new(true);
            out.effects.push(Effect::Focus {
                target,
                visible: true,
            });
            out
        };
        let Some(chip) = chip else {
            return match (toward_start, many.last()) {
                (Some(true), Some(last)) => focus(ListTarget::Item(last.clone())),
                _ => Outcome::new(false),
            };
        };
        let Some(place) = many.place_of(&chip) else {
            return Outcome::new(false);
        };
        let before = place.checked_sub(1).and_then(|place| many.at(place));
        let after = many.at(place + 1);
        match (press.key, toward_start) {
            (_, Some(true)) => match before {
                Some(key) => focus(ListTarget::Item(key.clone())),
                None => Outcome::new(true),
            },
            (_, Some(false)) => match after {
                Some(key) => focus(ListTarget::Item(key.clone())),
                None => focus(ListTarget::Owner),
            },
            (KeyName::Backspace | KeyName::Delete, _) => {
                let neighbor = before.or(after).cloned();
                let target = neighbor.map_or(ListTarget::Owner, ListTarget::Item);
                let focus = Effect::Focus {
                    target,
                    visible: true,
                };
                self.remove(rows, &chip, Some(focus))
            }
            (KeyName::Escape, _) => focus(ListTarget::Owner),
            _ => Outcome::new(false),
        }
    }

    fn remove<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        key: &K,
        then: Option<Effect<ListTarget<K>>>,
    ) -> Outcome<K> {
        let Committed::Many(many) = &mut self.committed else {
            return Outcome::new(false);
        };
        let label = many.label(rows, key).map(Cow::into_owned);
        if many.remove(key) == Write::Same {
            return Outcome::new(false);
        }
        let mut out = Outcome::changed().consumed();
        out.value = ValueChange::User;
        out.effects.push(Effect::Removed {
            target: ListTarget::Item(key.clone()),
            label,
        });
        out.effects.extend(then);
        out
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
        if let (KeyName::Backspace, Committed::Many(many)) = (press.key, &self.committed)
            && self
                .draft
                .as_the_field_shows_it()
                .is_none_or(|text| text.is_empty())
            && let Some(last) = many.last().cloned()
        {
            return self.remove(rows, &last, None);
        }
        if press.mods.secondary {
            return Outcome::new(false);
        }
        if matches!(press.key, KeyName::Enter) && press.repeat && self.takes_free_text() {
            // A held Enter submits the text once: its repeats submit nothing more.
            return Outcome::new(true);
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
            (KeyName::Enter, _) => self.enter(rows, popup),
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
            return self.choose(rows, popup, &view, index).consumed();
        }
        if self.takes_free_text() {
            // The text stays as the field shows it, and Enter goes on to the field, which
            // submits it.
            let mut out = self.close(popup, CloseReason::Selection);
            out.handled = false;
            return out;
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
        if self.is_multiple() {
            return self.toggle(rows, popup, view, index);
        }
        let before = self.value().to_value();
        self.committed.set_choice(Some(Choice {
            key: view.key(index).clone(),
            label_when_chosen: rows.label(view.source_index(index)).into_owned(),
        }));
        self.committed_and_closed(popup, before, CloseReason::Selection)
    }

    fn toggle<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        popup: &Popup,
        view: &Presentation<K>,
        index: usize,
    ) -> Outcome<K> {
        let Committed::Many(many) = &mut self.committed else {
            return Outcome::new(false);
        };
        if many.toggle(&Projected { rows, view }, index) == Write::Same {
            return Outcome::new(true);
        }
        let mut out = Outcome::changed().consumed();
        out.value = ValueChange::User;
        if let Draft::Typed { .. } = std::mem::replace(&mut self.draft, Draft::Clean) {
            out.editor = Some(self.committed_write());
        }
        self.pending = None;
        if let Some(open) = &mut self.one_open {
            open.highlight = match view.highlighted() {
                Some(at) => Highlight::User(view.key(at).clone()),
                None => Highlight::None,
            };
        }
        out.then(self.read(rows, popup, Reading::NewQuery))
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
        let typed = query.clone();
        let mut out = Outcome::changed().consumed();
        out.value = self.typed_text_is_the_value();
        out.editor = Some(EditorWrite::Draft {
            typed,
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

    fn settle_unheard(&mut self, popup: &Popup) -> Outcome<K> {
        let mut settled = self.settle_ended(popup);
        settled.value = ValueChange::None;
        settled
    }

    fn finish(&mut self, closed_by: ClosedBy) -> Outcome<K> {
        self.one_open = None;
        self.pending = None;
        if let (true, Draft::Typed { query, completion }) =
            (self.takes_free_text(), &mut self.draft)
        {
            // The text stays as the user left it, spaces and all. Escape drops only a
            // completion, which any other close accepts.
            let shown = completion.take();
            if closed_by == ClosedBy::AnythingElse {
                query.push_str(shown.as_deref().unwrap_or_default());
            }
            let mut out = Outcome::changed();
            out.value = self.typed_text_is_the_value();
            self.draft = Draft::Clean;
            if shown.is_some() {
                out.editor = Some(self.committed_write());
            }
            return out;
        }
        let draft = std::mem::replace(&mut self.draft, Draft::Clean);
        let left_in_the_field = match (closed_by, draft) {
            (_, Draft::Clean) => return Outcome::new(false),
            (_, Draft::Typed { .. }) if self.is_multiple() => {
                let mut out = Outcome::changed();
                out.editor = Some(self.committed_write());
                return out;
            }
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
        if let Committed::Many(many) = &mut self.committed {
            many.store_row_labels(rows);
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
        if count.is_said(self.filter_query()) {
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
        let (filter, query) = (self.filter, self.filter_query());
        let folded = fold(query.trim());
        let score = |source| filter.score(&rows.label(source), query, &folded);
        let mut view = listing(rows, 0..rows.len(), filter, query, score);
        view.highlights_nothing_on_its_own = self.takes_free_text() && rows.is_stale();
        view
    }
}

pub(crate) fn listing<C: Collection + ?Sized>(
    rows: &C,
    sources: impl Iterator<Item = usize>,
    filter: Filter,
    query: &str,
    score: impl Fn(usize) -> Option<f64>,
) -> Presentation<C::Key> {
    let row = |source, matched| Listed {
        source,
        key: rows.key(source),
        disabled: rows.disabled(source),
        kind: rows.row_kind(source),
        matched,
        selected: false,
        blocked: false,
    };
    let listed: Vec<Listed<C::Key>> = match filter.filters(query) {
        false => sources.map(|source| row(source, Vec::new())).collect(),
        true => {
            let marks = |source| filter.marks(&rows.label(source), query);
            let mut listed = Vec::new();
            for entry in listed_entries(rows, sources, score) {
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
        highlights_nothing_on_its_own: false,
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

fn listed_entries<C: Collection + ?Sized>(
    rows: &C,
    sources: impl Iterator<Item = usize>,
    score: impl Fn(usize) -> Option<f64>,
) -> Vec<Entry> {
    let mut entries = Entries::default();
    let mut group: Option<(usize, Vec<(f64, usize)>)> = None;
    for source in sources {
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
                let Some(score) = score(source) else {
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

    pub(crate) fn score(self, label: &str, query: &str, folded: &str) -> Option<f64> {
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

pub(crate) fn fold(text: &str) -> String {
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
