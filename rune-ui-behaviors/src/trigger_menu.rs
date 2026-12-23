use std::borrow::Cow;
use std::fmt::{Debug, Display};
use std::hash::Hash;
use std::ops::Range;
use std::rc::Rc;

use rune::{
    Align, AutoComplete, BudgetScope, Cx, El, HasPopup, Key, KeyEvent, Keybind, LiveRegion,
    PointerButton, PointerEvent, ScrollSpec, Side, TextEdit, TextStyle, Transition, Tx, col, el,
    text, text_input,
};
use ui_behaviors::RowKind;
use ui_behaviors::TriggerMenu as Machine;
use ui_behaviors::async_options::{RequestId, Status};
use ui_behaviors::overlay::Within;
use ui_behaviors::popup::{CloseReason, Input as PopupInput, Opener, PopupKind, PopupPolicy};
use ui_behaviors::trigger_menu::{
    Author, Dismissal, Edit, Entry, Field, Input, Insertion, Load, OpenChange, Outcome,
    QueryChange, Row, Selection,
};

use crate::keys::{self, Keys};
use crate::layer::{Layer, OnKey, Window};
use crate::lens::Lens;
use crate::popup::{self, Placement, Spot};
use crate::row::{self, Mounted, Places, Render, RowView};

type Decorate<S> = Rc<dyn Fn(&S, El) -> El>;
type RenderPart<S> = Rc<dyn Fn(&S) -> El>;
type RenderText<S> = Rc<dyn Fn(&S, &str) -> El>;
type OnSelect<S, K> = Rc<dyn Fn(&mut S, &Selection<K>, &mut Tx) -> Insertion>;
type OnOpenChange<S> = Rc<dyn Fn(&mut S, &OpenChange, &mut Tx) -> bool>;
type OnQueryChange<S> = Rc<dyn Fn(&mut S, &QueryChange, &mut Tx)>;
type OnLoad<S> = Rc<dyn Fn(&mut S, Load, &mut Tx)>;
type OnAbort<S> = Rc<dyn Fn(&mut S, RequestId, &mut Tx)>;
type OnSubmit<S> = Rc<dyn Fn(&mut S, &mut Tx)>;
type TokenMessage<S> = Rc<dyn Fn(&S, &TokenChange) -> String>;

/// What the app stores for one trigger menu. It holds the pure
/// [`ui_behaviors::TriggerMenu`](ui_behaviors::trigger_menu::TriggerMenu), the field's editor,
/// and what the menu last saw of it, which is the text with each token's label hidden, and the
/// tokens.
#[derive(Clone, Debug)]
pub struct TriggerMenuState<K> {
    machine: Machine<K>,
    editor: TextEdit,
    last_seen_text: String,
    /// Each token's id and label.
    last_seen_tokens: Vec<(String, String)>,
    pressed_outside: bool,
}

impl<K: Clone + Eq + Hash + Debug + Display> TriggerMenuState<K> {
    /// The field starts with `text` and the caret at its end.
    pub fn new(machine: Machine<K>, text: &str) -> Self {
        Self::with_editor(machine, TextEdit::new(text))
    }

    /// Over an editor the app built, such as a saved draft, or
    /// `TextEdit::new("").rich().allow_marks([]).allow_blocks([])` for text with
    /// [tokens](TriggerMenu#tokens) and no formatting.
    pub fn with_editor(machine: Machine<K>, editor: TextEdit) -> Self {
        TriggerMenuState {
            machine,
            last_seen_text: masked(&editor).into_owned(),
            last_seen_tokens: owned(tokens(&editor)),
            editor,
            pressed_outside: false,
        }
    }

    /// The menu, which says whether it is open, the query, the highlight, the hint and the
    /// status.
    pub fn menu(&self) -> &Machine<K> {
        &self.machine
    }

    /// The field's text.
    pub fn text(&self) -> &str {
        &self.editor.text
    }

    /// The field's editor, for the app's own edits. [`TriggerMenu::poll`] tells the menu of
    /// each, as an edit that can move or close a match and never opens one. A load that lands
    /// after it opens none either, until the user edits or something else opens the list.
    pub fn editor_mut(&mut self) -> &mut TextEdit {
        &mut self.editor
    }

    /// Replaces `range` of the text with a [token](TriggerMenu#tokens) that reads `label`, then
    /// puts a space after it unless whitespace follows, as one undo step. The caret goes after
    /// the space it wrote, else right after the token. The field keeps `id` beside the token,
    /// where the app finds it in [`TextEdit::pills`]. An empty label, a secure field and a label
    /// the field's length limit can't take whole change nothing, and the space goes in only
    /// where the limit takes it.
    ///
    /// Call it from [`TriggerMenu::on_select`] with [`Selection::range`], and return
    /// [`Insertion::Nothing`].
    pub fn insert_token(&mut self, range: Range<usize>, id: impl Into<String>, label: &str) {
        if label.is_empty() || self.editor.is_secure() || !self.takes(range.clone(), label) {
            return;
        }
        self.editor.undo_group(|editor| {
            editor.replace_with_pill(range, id, label);
            let (_, end) = editor.range();
            if !editor.text[end..].starts_with(char::is_whitespace) {
                editor.insert(" ");
            }
        });
    }

    /// Whether the field's length limit takes `label` whole in place of `range` and the tokens it
    /// cuts, as Rune limits the app's own inserts. A field already past its limit takes what
    /// doesn't make it longer. Rune's `replace_with_pill` checks no limit.
    fn takes(&self, range: Range<usize>, label: &str) -> bool {
        let Some(budget) = self.editor.input_budget() else {
            return true;
        };
        if budget.scope() != BudgetScope::AllEdits {
            return true;
        }
        let text = self.editor.text.as_str();
        let end = text.floor_char_boundary(range.end.max(range.start));
        let start = text.floor_char_boundary(range.start.min(end));
        let cut = |(token, _): &(Range<usize>, &str)| token.start < end && start < token.end;
        let tokens = self.editor.pills().filter(cut);
        let (start, end) = tokens.fold((start, end), |(a, b), (token, _)| {
            (a.min(token.start), b.max(token.end))
        });
        let before = budget.measure(text);
        let after = before - budget.measure(&text[start..end]) + budget.measure(label);
        after <= budget.max() || after <= before
    }

    /// Replaces `range` with `text` as one undo step. It leaves alone what both hold, so a token
    /// whose label `text` still holds as words of its own stays a token. The range ends where
    /// the text does, which can be short of what the machine wrote before, as where a length
    /// limit took less. The caret goes after what the field took.
    fn write(&mut self, range: Range<usize>, text: &str) {
        let held = self.editor.text.as_str();
        let end = held.floor_char_boundary(range.end);
        let range = held.floor_char_boundary(range.start.min(end))..end;
        let edit = Edit::between(&held[range.clone()], text);
        let differs = range.start + edit.range.start..range.start + edit.range.end;
        let with = &text[edit.range.start..edit.range.start + edit.inserted];
        let joins = |c: Option<char>| c.is_some_and(|c| !c.is_whitespace());
        let changes = |token: Range<usize>| {
            let holds = |at: usize| token.start < at && at < token.end;
            holds(differs.start)
                || holds(differs.end)
                || (token.end == differs.start && joins(with.chars().next()))
                || (token.start == differs.end && joins(with.chars().next_back()))
        };
        let (replaced, with, kept) = match self.editor.pills().any(|(token, _)| changes(token)) {
            true => (range, text, 0),
            false => (differs, with, text.len() - edit.range.start - edit.inserted),
        };
        self.editor.undo_group(|editor| {
            editor.set_selection(replaced.start, replaced.end);
            editor.insert(with);
            let (_, end) = editor.range();
            editor.set_caret(end + kept);
        });
        self.last_seen_text = masked(&self.editor).into_owned();
    }

    fn unseen_edit(&mut self) -> Option<Edit> {
        let text = masked(&self.editor);
        if self.editor.is_composing() || text == self.last_seen_text {
            return None;
        }
        let edit = Edit::between(&self.last_seen_text, &text);
        self.last_seen_text = text.into_owned();
        Some(edit)
    }

    /// The tokens that went and came since this was last asked. One that moved did neither.
    fn unseen_tokens(&mut self) -> Vec<TokenChange> {
        let seen = self.last_seen_tokens.iter();
        let same = seen.map(|(id, label)| (id.as_str(), label.as_str()));
        if tokens(&self.editor).eq(same) {
            return Vec::new();
        }
        let mut inserted = owned(tokens(&self.editor));
        let mut removed = std::mem::replace(&mut self.last_seen_tokens, inserted.clone());
        inserted.retain(
            |token| match removed.iter().position(|held| held == token) {
                Some(at) => {
                    removed.remove(at);
                    false
                }
                None => true,
            },
        );
        let removed = removed
            .into_iter()
            .map(|(id, label)| TokenChange::Removed { id, label });
        let inserted = inserted.into_iter();
        let inserted = inserted.map(|(id, label)| TokenChange::Inserted { id, label });
        removed.chain(inserted).collect()
    }
}

/// A token the user's edit, or a choice, put into the text or took out of it, for
/// [`TriggerMenu::token_message`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TokenChange {
    /// The token came into the text.
    Inserted {
        /// The app's id for it.
        id: String,
        /// What it reads in the text.
        label: String,
    },
    /// The token went out of the text.
    Removed {
        /// The app's id for it.
        id: String,
        /// What it read in the text.
        label: String,
    },
}

fn tokens(editor: &TextEdit) -> impl Iterator<Item = (&str, &str)> {
    (editor.pills()).map(|(at, id)| (id, &editor.text[at]))
}

fn owned<'a>(tokens: impl Iterator<Item = (&'a str, &'a str)>) -> Vec<(String, String)> {
    tokens
        .map(|(id, label)| (id.to_owned(), label.to_owned()))
        .collect()
}

/// The text with each token's label hidden, so the menu finds no trigger and no query in it.
/// A label reads as U+FFFC, as vercel's tokens read, and NUL fills the bytes U+FFFC's three
/// don't, so every offset stays where it was. The menu ends any query at either, and lets a
/// trigger follow either.
fn masked(editor: &TextEdit) -> Cow<'_, str> {
    let mut masked = String::new();
    for (pill, _) in editor.pills() {
        masked.push_str(&editor.text[masked.len()..pill.start]);
        masked.push_str(&"\0".repeat(pill.len() % 3));
        masked.push_str(&"\u{FFFC}".repeat(pill.len() / 3));
    }
    if masked.is_empty() {
        return Cow::Borrowed(&editor.text);
    }
    masked.push_str(&editor.text[masked.len()..]);
    Cow::Owned(masked)
}

/// The trigger menu's parts, each already wired, for the kit to lay out. The list and the
/// hint go into the [`Layer`] at the caret.
#[non_exhaustive]
pub struct TriggerMenuParts {
    /// The text field, already keyed, named and wired.
    pub field: El,
    /// The status, a polite `status` region outside the list that says the count and the keys
    /// a moment after typing pauses, vercel's `TriggerMenuStatus`. Place it anywhere; it
    /// draws its words, and the kit can hide them from view.
    pub status: El,
}

/// Suggestions at the caret of a text field after a trigger such as `@`, `/` or `#`, over a
/// [`TriggerMenuState`] in the app's root state `S`, vercel's `TriggerMenu`. It is a cheap
/// descriptor, built where needed, in `view`, in the app's `poll` and in handlers.
///
/// The machine decides what opens, what lists and what a choice writes, as
/// [`ui_behaviors::trigger_menu`] says. The adapter follows the field. Every edit the user makes
/// goes to the machine as the user's, the app's own edits through
/// [`TriggerMenuState::editor_mut`] as the app's, and every caret move as one.
///
/// Each write is its own undo step. A choice the app doesn't edit is one step, unless it
/// accepts an item's last argument. That argument's label is written before the app hears the
/// choice, so it is a step of its own before the choice's write, unless it is the text already
/// typed. Each edit the app makes in [`TriggerMenu::on_select`] is a step of its own too. Rune
/// `0424025` has no way to join writes into one history entry across the app's callback.
///
/// # Roles
///
/// A [single-line](TriggerMenu::single_line) field is a `combobox`, as vercel's `<input>` and
/// the APG's combobox pattern have it. A multi-line field, the default, keeps the text field's
/// own role, as vercel's `<textarea>` does, since a combobox takes no multi-line text. Both
/// say they complete from a list (`autoComplete` `list`), that they open a `listbox`, whether
/// it is expanded, which element it is, and the active option. Focus stays in the field, and the
/// highlighted option is the field's `active_descendant` once an arrow moved it, and reads
/// selected. The list is a `listbox` named as the field, with options, a `group` around each
/// group's options named by its label, and separators never read. A disabled option reads
/// disabled and takes no pointer. The list reads busy while its items load. The hint is ghost
/// text at the caret, hidden from readers, which hear the status instead.
///
/// # Closing
///
/// Escape closes the list and dismisses the match. A press outside the field and the list,
/// focus leaving the field, and the window losing focus close the list with their reasons,
/// as the window's [`Overlays`](ui_behaviors::Overlays) see them and [`TriggerMenu::poll`]
/// settles them. Escape with no list open dismisses a current match, else goes to the field's
/// level, as [`Layer::field`] sends it, so it closes a dialog the field sits in. Do not pass the
/// field through [`Layer::field`] yourself. The shortcut, Control+Space by default
/// ([`TriggerMenu::shortcut`]), reopens the match at the caret.
///
/// The app runs [`TriggerMenu::poll`] from its one `poll`, every frame, through
/// [`Window::poll_with`]. It settles those closes, reports the app's edits, starts a load
/// after vercel's 150 ms pause and says the status 350 ms after the last change.
///
/// # Tokens
///
/// For mentions, files or commands inside text, give `TriggerMenu` a rich [`TextEdit`] and
/// insert tokens from `on_select`. Rune's field keeps each token whole.
///
/// A token is a [`Mark::Pill`](rune::Mark::Pill), a label the field draws as a chip, with an id
/// of the app's. One arrow press crosses it, one Backspace or Delete takes it out, a selection
/// that touches it covers it, and an Undo brings it back. Cut, copy and drag keep it within the
/// app, and it pastes elsewhere as its label.
///
/// The app hands its editor to [`TriggerMenuState::with_editor`], inserts a token with
/// [`TriggerMenuState::insert_token`], reads the tokens back from [`TextEdit::pills`], and saves
/// them with [`TextEdit::to_html`]. What a token stands for stays in the app's state, by id. The
/// adapter takes none of the field's token handlers, so [`TriggerMenu::field`] can set
/// `pill_style`, `pill_icon`, `pill_copy_text` and `on_pill_press` on it.
///
/// The menu never reads a token's label as typed text. A trigger in a label opens nothing, a
/// query ends where a token starts, whatever the trigger's query `char`s accept, and a trigger
/// typed right after a token opens the list. A token pasted into a free-text argument stays one
/// once the argument is accepted, and its value is the label, unless spaces come before it in
/// the argument, which turn it into text. The argument's query holds filler in the token's
/// place: U+FFFC, and NUL for the bytes left over.
///
/// A screen reader hears each token the user's edit or a choice puts in or takes out, as
/// [`TriggerMenu::token_message`] words it. Several changes at once are one message, a choice's
/// write and what `on_select` does included. An edit the app makes through
/// [`TriggerMenuState::editor_mut`], such as loading a draft, says nothing outside `on_select`.
/// Nor does an edit that leaves the text as it was, such as a token pasted over another with the
/// same label, since Rune reports no input then.
///
/// What a screen reader says as the caret crosses a token is untested. Rune gives it the label
/// as plain text in the field's value, with no role.
///
/// Differences from vercel's Token Input at `21c2516`:
///
/// - The value is the field's text and [`TextEdit::pills`]. Vercel's is an array of strings and
///   token objects, with a codec that writes `[@label](type:value)`.
/// - Only a copy made in this app pastes as tokens, so text from outside can't forge one.
///   Vercel reads any pasted text in its codec's form. An app can read its own form in
///   `on_input_paste`.
/// - A token has no remove button, since a Rune field draws no elements in one. Vercel's is
///   for the pointer alone, and readers skip it.
/// - Backspace and Delete take a token out, vercel's `tokenDeletion` `whole`, its default.
///   Its `select` and `revert` are left out.
/// - Nothing marks a token as pending. The app shows a token's status in `pill_style`, and a
///   label it changes or a token it takes out is an undo step. Vercel patches a pending token
///   outside the history.
/// - A length limit counts a token's label, and text pasted into a field that has one loses
///   its tokens. Vercel counts a token as one.
/// - The default message names no kind, such as vercel's "Inserted mention Ada", since only the
///   app knows a token's kind from its id.
/// - An Undo or a Redo that brings a token back says so. Vercel says only what they take out.
///   One that turns a token into the same text, or back, says nothing, since Rune reports no
///   change of the text.
///
/// Differences from vercel's `TriggerMenu` at `35162ea`, past the machine's:
///
/// - The list sits below the caret, as Rune's [`Cx::caret`] reports it. Vercel places it at
///   the trigger's start.
/// - A multi-line field says whether the list is expanded. Vercel's `<textarea>` can't, since
///   ARIA gives a textbox no `aria-expanded`, and AccessKit has no such rule.
/// - Focus leaving the field closes the list as [`Dismissal::FocusOut`]. Vercel's text field
///   reports a blur as a caret move.
/// - A close the window makes for another reason, its level closing or the field leaving the
///   view, ends the match as the app's close.
/// - The pointer highlights what it moves onto, touch included. Vercel leaves touch out.
/// - Loads run through the app. [`TriggerMenu::on_load`] hears each [`Load`], and
///   [`TriggerMenu::loaded`] hands its result back.
pub struct TriggerMenu<S, K> {
    wiring: Wiring<S, K>,
    style: TextStyle,
    single_line: bool,
    field: Decorate<S>,
    surface: RenderPart<S>,
    render: Render<S, K>,
    group: row::Group<S>,
    group_label: RenderText<S>,
    separator: RenderPart<S>,
    empty: Option<RenderPart<S>>,
    hint: RenderText<S>,
    status: RenderText<S>,
    placement: Placement,
    transition: Option<Transition>,
}

struct Wiring<S, K> {
    keys: Keys,
    window: Window<S>,
    lens: Lens<S, (), TriggerMenuState<K>>,
    shortcut: Rc<Keybind>,
    select: Option<OnSelect<S, K>>,
    open_change: Option<OnOpenChange<S>>,
    query_change: Option<OnQueryChange<S>>,
    load: Option<OnLoad<S>>,
    abort: Option<OnAbort<S>>,
    submit: Option<OnSubmit<S>>,
    token_message: TokenMessage<S>,
}

impl<S, K> Clone for Wiring<S, K> {
    fn clone(&self) -> Self {
        Wiring {
            keys: self.keys,
            window: self.window,
            lens: self.lens,
            shortcut: self.shortcut.clone(),
            select: self.select.clone(),
            open_change: self.open_change.clone(),
            query_change: self.query_change.clone(),
            load: self.load.clone(),
            abort: self.abort.clone(),
            submit: self.submit.clone(),
            token_message: self.token_message.clone(),
        }
    }
}

struct Told {
    handled: bool,
    changed: bool,
}

impl<S: 'static, K> TriggerMenu<S, K>
where
    K: Clone + Eq + Hash + Debug + Display + 'static,
{
    /// `scope` keys the field and prefixes every other part's key, and names the menu in
    /// `window`'s overlays; unique in the window.
    pub fn new(
        scope: &'static str,
        window: Window<S>,
        lens: Lens<S, (), TriggerMenuState<K>>,
    ) -> Self {
        TriggerMenu {
            wiring: Wiring {
                keys: Keys::new(scope),
                window,
                lens,
                shortcut: Rc::new(Keybind::new("ctrl+space")),
                select: None,
                open_change: None,
                query_change: None,
                load: None,
                abort: None,
                submit: None,
                token_message: Rc::new(|_, change| match change {
                    TokenChange::Inserted { label, .. } => format!("Inserted {label}"),
                    TokenChange::Removed { label, .. } => format!("Removed {label}"),
                }),
            },
            style: TextStyle::new(14.0, 400.0),
            single_line: false,
            field: Rc::new(|_, field| field),
            surface: Rc::new(|_| col()),
            render: row::label_only(),
            group: row::full_width(),
            group_label: Rc::new(|_, label| text(label.to_owned())),
            separator: Rc::new(|_| el().h(1.0).w_full()),
            empty: None,
            hint: Rc::new(|_, hint| text(hint.to_owned())),
            status: Rc::new(|_, said| text(said.to_owned())),
            placement: Placement::default(),
            transition: None,
        }
    }

    /// The kit's field, which sizes and paints the text input it is handed. The adapter adds its
    /// key, name, states and handlers afterwards.
    pub fn field(mut self, decorate: impl Fn(&S, El) -> El + 'static) -> Self {
        self.field = Rc::new(decorate);
        self
    }

    /// The field's text style. Defaults to 14 points, regular.
    pub fn text_style(mut self, style: TextStyle) -> Self {
        self.style = style;
        self
    }

    /// A one-line field, which is a `combobox`, as vercel's `<input>`. Defaults to a
    /// multi-line field, as vercel's `<textarea>`.
    pub fn single_line(mut self) -> Self {
        self.single_line = true;
        self
    }

    /// The keys that reopen the match at the caret. Defaults to `ctrl+space`, vercel's.
    pub fn shortcut(mut self, shortcut: Keybind) -> Self {
        self.wiring.shortcut = Rc::new(shortcut);
        self
    }

    /// The kit's list box (fill, padding, maximum height). The items go inside it and it
    /// scrolls. Defaults to a plain column.
    pub fn surface(mut self, render: impl Fn(&S) -> El + 'static) -> Self {
        self.surface = Rc::new(render);
        self
    }

    /// The kit's visuals for one item. [`RowView::active`] and [`RowView::selected`] both say
    /// it holds the highlight. Defaults to the label as text, unmarked.
    pub fn row(mut self, render: impl Fn(&S, &RowView<'_, K>) -> El + 'static) -> Self {
        self.render = Rc::new(render);
        self
    }

    /// The kit's box around one group's label and items. Defaults to a column as wide as the
    /// list.
    pub fn group(mut self, render: impl Fn(&S) -> El + 'static) -> Self {
        self.group = Rc::new(render);
        self
    }

    /// The kit's visuals for a group's label, vercel's `TriggerMenuGroupLabel`. The group is
    /// named by the label, so readers hear the words once. Defaults to the label as text.
    pub fn group_label(mut self, render: impl Fn(&S, &str) -> El + 'static) -> Self {
        self.group_label = Rc::new(render);
        self
    }

    /// The kit's visuals for a separator, never read. Defaults to an empty line a point tall.
    pub fn separator(mut self, render: impl Fn(&S) -> El + 'static) -> Self {
        self.separator = Rc::new(render);
        self
    }

    /// The empty message, vercel's `TriggerMenuEmpty`, a polite `status` in the open list while
    /// it lists no item and none load, as vercel's `isEmpty` says. It shows only with
    /// [`Config::empty_part`](ui_behaviors::trigger_menu::Config::empty_part) set, which keeps
    /// the list open while nothing matches.
    pub fn empty_message(mut self, render: impl Fn(&S) -> El + 'static) -> Self {
        self.empty = Some(Rc::new(render));
        self
    }

    /// The kit's ghost text at the caret, given the hint. Defaults to the hint as text.
    pub fn hint(mut self, render: impl Fn(&S, &str) -> El + 'static) -> Self {
        self.hint = Rc::new(render);
        self
    }

    /// The kit's status, given the words it says. Defaults to the words as text.
    pub fn status(mut self, render: impl Fn(&S, &str) -> El + 'static) -> Self {
        self.status = Rc::new(render);
        self
    }

    /// Where the list sits against the caret. Defaults to below it, start-aligned, 4 points
    /// away.
    pub fn placement(mut self, placement: Placement) -> Self {
        self.placement = placement;
        self
    }

    /// The list's motion.
    pub fn transition(mut self, transition: Transition) -> Self {
        self.transition = Some(transition);
        self
    }

    /// The app's `onSelect`, which hears each chosen item with its arguments and answers with
    /// what replaces the match, vercel's `details.insert` and `details.preventDefault()`. Without
    /// it the default text replaces the match.
    ///
    /// It can edit the field through [`TriggerMenuState::editor_mut`]. An edit wholly before or
    /// after the text the choice replaces moves the choice's write along. An edit that reaches
    /// into that text ends the write, so the app's text stands and nothing is written over it.
    /// The write puts the caret after what it inserts, so a caret or selection set here survives
    /// only a choice that writes nothing. Each edit made here is its own undo step, between the
    /// last argument's label and the choice's write, as [`TriggerMenu`] says.
    pub fn on_select(
        mut self,
        select: impl Fn(&mut S, &Selection<K>, &mut Tx) -> Insertion + 'static,
    ) -> Self {
        self.wiring.select = Some(Rc::new(select));
        self
    }

    /// The app's `onOpenChange`, which hears the list open and close. It returns `false` to
    /// refuse, vercel's `details.cancel()`, which puts the list back as it was.
    pub fn on_open_change(
        mut self,
        change: impl Fn(&mut S, &OpenChange, &mut Tx) -> bool + 'static,
    ) -> Self {
        self.wiring.open_change = Some(Rc::new(change));
        self
    }

    /// The app's `onQueryChange`, which hears the query change while a match is current.
    pub fn on_query_change(
        mut self,
        change: impl Fn(&mut S, &QueryChange, &mut Tx) + 'static,
    ) -> Self {
        self.wiring.query_change = Some(Rc::new(change));
        self
    }

    /// Runs a loader's [`Load`] for a trigger or an argument whose items load. The app hands
    /// the result back with [`TriggerMenu::loaded`], now or later. A menu with loaders and no
    /// handler stays loading.
    pub fn on_load(mut self, load: impl Fn(&mut S, Load, &mut Tx) + 'static) -> Self {
        self.wiring.load = Some(Rc::new(load));
        self
    }

    /// Stops a load the menu no longer needs, vercel's `AbortSignal`. Its result would be
    /// refused anyway.
    pub fn on_abort(mut self, abort: impl Fn(&mut S, RequestId, &mut Tx) + 'static) -> Self {
        self.wiring.abort = Some(Rc::new(abort));
        self
    }

    /// Submits the field for an item whose [`After::Submit`](ui_behaviors::trigger_menu::After)
    /// Enter chose, as vercel submits the form.
    pub fn on_submit(mut self, submit: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.wiring.submit = Some(Rc::new(submit));
        self
    }

    /// What a screen reader hears as a [token](TriggerMenu#tokens) comes or goes. Defaults to
    /// "Inserted Ada" and "Removed Ada" for a token labelled `Ada`. An app with several kinds
    /// says the kind too, as vercel does, such as "Inserted mention Ada". An empty string says
    /// nothing.
    pub fn token_message(mut self, words: impl Fn(&S, &TokenChange) -> String + 'static) -> Self {
        self.wiring.token_message = Rc::new(words);
        self
    }

    /// The field and the status, as `layout` places them, with the field's role, name and
    /// states. `name` names the field and the list. While open, the list goes into `layer`
    /// below the caret, and the hint beside it. It lists the menu's rows once, in O(rows).
    pub fn view(
        &self,
        s: &S,
        cx: &Cx<S>,
        name: &str,
        layer: &mut Layer<S>,
        layout: impl FnOnce(TriggerMenuParts) -> El,
    ) -> El {
        let wiring = &self.wiring;
        let keys = wiring.keys;
        let (id, lens) = (keys.id(), wiring.lens);
        let within = layer.within();
        let level_key = layer.field_handler();
        layer.site(keys.owner(), false);
        let state = (wiring.lens.read)(s).1;
        let machine = &state.machine;
        let open = machine.is_open();
        let input = text_input(&state.editor, self.style);
        let input = match self.single_line {
            true => input.single_line(),
            false => input,
        };
        let field = (self.field)(s, input)
            .key(keys.owner())
            .label(name.to_owned());
        let field = match self.single_line {
            true => field.role("combobox"),
            false => field,
        };
        let (on_change, on_moved, on_key) = (wiring.clone(), wiring.clone(), wiring.clone());
        let field = field
            .expanded(open)
            .has_popup(HasPopup::Listbox)
            .controls(keys.popup())
            .auto_complete(AutoComplete::List)
            .on_edit(move |s: &mut S| &mut (lens.split)(s).1.editor)
            .on_input_change(move |s: &mut S, tx: &mut Tx| {
                let _ = on_change.tell_unseen_edit(s, tx, within, Author::User);
            })
            .on_input_selection(move |s: &mut S, tx: &mut Tx| on_moved.caret_moved(s, tx, within))
            .on_input_key(keys::shows_ring(
                move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                    on_key.field_key(s, ev, tx, within, &level_key)
                },
            ))
            .on_any_press(
                move |_: &mut S, _: PointerButton, p: PointerEvent, tx: &mut Tx| {
                    crate::layer::hit_test(tx, &p, move |s: &mut S, hit, _| {
                        if !crate::layer::landed_in(hit, id) {
                            (lens.split)(s).1.pressed_outside = true;
                        }
                    });
                },
            );
        let field = match machine.active_descendant() {
            Some(key) => field.active_descendant(keys.row(key)),
            None => field,
        };
        let field = crate::layer::polls_when_focus_moves(field);
        let field = crate::layer::press_zone(field, id, within);

        let caret = cx.caret(keys.owner());
        let origin = keys.part("caret-origin");
        let marker = match (caret, cx.window_layout(&origin)) {
            (Some([x, y, w, h]), Some([left, top, _, _])) => Some(
                el().key(keys.part("caret"))
                    .absolute(x - left, y - top)
                    .size(w.max(1.0), h)
                    .instant_changes(),
            ),
            _ => None,
        };
        let anchor = match marker {
            Some(_) => keys.part("caret"),
            None => keys.owner().to_owned(),
        };
        let origin = el()
            .key(origin)
            .size(0.0, 0.0)
            .anchored(keys.owner(), Side::Top, Align::Start, 0.0)
            .instant_changes()
            .children(marker);
        layer.overlay(origin.a11y_hidden().inert());
        if caret.is_some() && !machine.hint().is_empty() {
            let hint = (self.hint)(s, machine.hint())
                .key(keys.part("hint"))
                .anchored(anchor.clone(), Side::Right, Align::Start, 0.0)
                .instant_changes()
                .a11y_hidden()
                .inert();
            layer.overlay(hint);
        }
        if open {
            let list = crate::layer::press_zone(self.list(s, name, &anchor), id, within);
            layer.overlay(crate::layer::sees_presses(list, wiring.window, id));
        }
        let said = machine.said().to_string();
        let status = (self.status)(s, &said)
            .key(keys.part("status"))
            .role("status")
            .live_region(LiveRegion::Polite);
        layout(TriggerMenuParts { field, status })
    }

    fn list(&self, s: &S, name: &str, anchor: &str) -> El {
        let wiring = &self.wiring;
        let keys = wiring.keys;
        let machine = &(wiring.lens.read)(s).1.machine;
        let rows: Vec<Row<'_, K>> = machine.rows().collect();
        let kind = |row: &Row<'_, K>| match row {
            Row::Item { .. } => RowKind::Choice,
            Row::Group(_) => RowKind::GroupHeader,
            Row::Separator => RowKind::Separator,
        };
        let places = Places::of(rows.len(), |index| kind(&rows[index]));
        let mounted = rows.iter().enumerate().map(|(index, row)| {
            let mark = index.to_string();
            match *row {
                Row::Item {
                    item,
                    highlighted,
                    matched,
                } => {
                    let view = RowView {
                        index,
                        key: &item.key,
                        label: Cow::Borrowed(item.label.as_str()),
                        kind: RowKind::Choice,
                        selected: highlighted,
                        active: highlighted,
                        disabled: item.disabled,
                        matched,
                    };
                    let option = row::option((self.render)(s, &view), keys, &view, &places);
                    let option = self.takes_the_pointer(option.focusable(false), item);
                    Mounted::of(RowKind::Choice, &mark, &item.label, option)
                }
                Row::Group(label) => {
                    let visuals = (self.group_label)(s, label);
                    let header = visuals.key(keys.part(&format!("label/{index}")));
                    Mounted::of(RowKind::GroupHeader, &mark, label, header.a11y_hidden())
                }
                Row::Separator => {
                    let line = (self.separator)(s).key(keys.part(&format!("separator/{index}")));
                    Mounted::of(RowKind::Separator, &mark, "", line.a11y_hidden())
                }
            }
        });
        let listed = row::in_groups(keys, || (self.group)(s), mounted.collect::<Vec<_>>());
        let no_item = !rows.iter().any(|row| matches!(row, Row::Item { .. }));
        let empty = no_item && machine.loading() != Status::Loading;
        let empty = (self.empty.as_ref()).filter(|_| empty).map(|render| {
            let message = render(s).key(keys.part("empty")).role("status");
            message.live_region(LiveRegion::Polite)
        });
        let Placement { side, align, gap } = self.placement;
        let surface = (self.surface)(s)
            .key(keys.popup())
            .role("listbox")
            .label(name.to_owned())
            .focus_group()
            .preserve_focus_on_press(true)
            .instant_changes()
            // A press no option takes (a disabled one, the padding) stops here: with no
            // handler it would reach the page under the list.
            .on_press(|_: &mut S| {})
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .anchored_fit(anchor.to_owned(), side, align, gap)
            .busy(machine.loading() == Status::Loading)
            .children(listed)
            .children(empty);
        match self.transition {
            Some(transition) => surface.transition(transition),
            None => surface,
        }
    }

    fn takes_the_pointer(&self, option: El, item: &ui_behaviors::trigger_menu::Item<K>) -> El {
        if item.disabled {
            return option;
        }
        let (on_move, on_press) = (self.wiring.clone(), self.wiring.clone());
        let (moved_over, pressed) = (item.key.clone(), item.key.clone());
        option
            .on_pointer_move_local(move |s: &mut S, _: PointerEvent, tx: &mut Tx| {
                let within = on_move.level(s);
                let told = on_move.run(s, tx, within, Input::Hover(moved_over.clone()));
                if !told.changed {
                    tx.live_only();
                }
            })
            .on_press(move |s: &mut S, tx: &mut Tx| {
                let within = on_press.level(s);
                let _ = on_press.run(s, tx, within, Input::Press(pressed.clone()));
            })
    }

    /// Call from the app's one `poll`, every frame, through [`Window::poll_with`]. It tells the
    /// menu of the app's own edits, settles a close the window made (an outside press, focus
    /// leaving, the window's blur), and runs the menu's timers. Returns whether state changed.
    /// Each input lists the menu's items again when its level, query or items change, in
    /// O(items × label × query).
    pub fn poll(&self, s: &mut S, _now: f64, tx: &mut Tx) -> bool {
        let wiring = &self.wiring;
        let within = wiring.level(s);
        let focused = wiring.focused(tx);
        let mut changed = wiring.tell_unseen_edit(s, tx, within, Author::App);
        let pressed_outside = std::mem::take(&mut (wiring.lens.split)(s).1.pressed_outside);
        let overlays = (wiring.window.read)(s);
        let closed = !overlays.is_open(wiring.keys.id());
        if closed && (wiring.lens.read)(s).1.machine.is_open() {
            let reason = match () {
                _ if !overlays.window_focused() => Some(Dismissal::WindowBlur),
                _ if pressed_outside => Some(Dismissal::OutsidePress),
                _ if !focused => Some(Dismissal::FocusOut),
                _ => None,
            };
            let input = match reason {
                Some(reason) => Input::Dismiss {
                    reason,
                    dismissible: true,
                },
                None => Input::Close,
            };
            changed |= wiring.transact(s, tx, within, input, focused).changed;
        }
        let wake = (wiring.lens.read)(s).1.machine.next_wake();
        if wake.is_some_and(|wake| wake <= tx.clock()) {
            changed |= wiring.transact(s, tx, within, Input::Tick, focused).changed;
        }
        changed
    }

    /// The controller's `open`, which focuses the field, types the trigger at the caret unless a
    /// match for it is there, and opens the match. `None` is the first trigger.
    pub fn open(&self, s: &mut S, trigger: Option<&str>, tx: &mut Tx) {
        let wiring = &self.wiring;
        tx.focus(wiring.keys.owner(), false);
        let within = wiring.level(s);
        wiring.tell_unseen_edit(s, tx, within, Author::App);
        let _ = wiring.transact(s, tx, within, Input::Open { trigger }, true);
    }

    /// The controller's `setOpen`. `false` ends the match without dismissing it, and `true`
    /// opens the current match or the match at the caret.
    pub fn set_open(&self, s: &mut S, open: bool, tx: &mut Tx) {
        let within = self.wiring.level(s);
        let _ = self.wiring.run(s, tx, within, Input::SetOpen(open));
    }

    /// The controller's `close`, which ends the match without dismissing it.
    pub fn close(&self, s: &mut S, tx: &mut Tx) {
        let within = self.wiring.level(s);
        let _ = self.wiring.run(s, tx, within, Input::Close);
    }

    /// The controller's `insert`. `text` replaces the current match and closes the menu, or
    /// goes in at the caret with no match, as one undo step.
    pub fn insert(&self, s: &mut S, text: &str, tx: &mut Tx) {
        let within = self.wiring.level(s);
        let _ = self.wiring.run(s, tx, within, Input::Insert(text));
    }

    /// Hands back the result of the [`Load`] [`TriggerMenu::on_load`] heard. Entries land only
    /// while it is still the current request.
    pub fn loaded(&self, s: &mut S, id: RequestId, result: Result<Vec<Entry<K>>, ()>, tx: &mut Tx) {
        let within = self.wiring.level(s);
        let _ = self.wiring.run(s, tx, within, Input::Loaded { id, result });
    }
}

impl<S: 'static, K> Wiring<S, K>
where
    K: Clone + Eq + Hash + Debug + Display + 'static,
{
    fn spot(&self, within: Within) -> Spot<S> {
        Spot {
            window: self.window,
            id: self.keys.id(),
            policy: PopupPolicy::preset(PopupKind::Combobox),
            within,
        }
    }

    fn level(&self, s: &S) -> Within {
        (self.window.read)(s)
            .site(self.keys.owner())
            .map_or(Within::PAGE, |site| site.within)
    }

    fn focused(&self, tx: &Tx) -> bool {
        tx.focused() == Some(self.keys.owner())
    }

    fn caret_moved(&self, s: &mut S, tx: &mut Tx, within: Within) {
        let _ = self.run(s, tx, within, Input::CaretMoved);
    }

    fn field_key(
        &self,
        s: &mut S,
        ev: &KeyEvent,
        tx: &mut Tx,
        within: Within,
        level_key: &OnKey<S>,
    ) -> bool {
        self.tell_unseen_edit(s, tx, within, Author::App);
        let state = (self.lens.read)(s).1;
        let (composing, open) = (state.editor.is_composing(), state.machine.is_open());
        if !composing && self.shortcut.matches_tx(ev, tx) {
            return self.transact(s, tx, within, Input::Shortcut, true).handled;
        }
        if ev.key == Key::Escape && !composing && open {
            let dismiss = Input::Dismiss {
                reason: Dismissal::EscapeKey,
                dismissible: true,
            };
            let _ = self.transact(s, tx, within, dismiss, true);
            return true;
        }
        let Some(press) = keys::press(ev, tx) else {
            return false;
        };
        if self
            .transact(s, tx, within, Input::Key(press), true)
            .handled
        {
            return true;
        }
        ev.key == Key::Escape && !composing && level_key(s, ev, tx)
    }

    /// Rune runs the field's `on_input_change` after each edit the user makes in it, an input
    /// method's commit included, and never after an edit the app makes. So that handler alone
    /// passes [`Author::User`], and only the user's edit says which tokens it changed.
    fn tell_unseen_edit(&self, s: &mut S, tx: &mut Tx, within: Within, by: Author) -> bool {
        match by {
            Author::User => self.say_tokens(s, tx),
            Author::App => {
                let _ = (self.lens.split)(s).1.unseen_tokens();
            }
        }
        self.tell_edit(s, tx, within, by)
    }

    /// Tells the menu of the edit it hasn't seen, and leaves the tokens it changed unsaid.
    fn tell_edit(&self, s: &mut S, tx: &mut Tx, within: Within, by: Author) -> bool {
        let Some(edit) = (self.lens.split)(s).1.unseen_edit() else {
            return false;
        };
        let focused = self.focused(tx);
        let edited = Input::Edited { edit, by };
        self.transact(s, tx, within, edited, focused).changed
    }

    fn say_tokens(&self, s: &mut S, tx: &mut Tx) {
        let changes = (self.lens.split)(s).1.unseen_tokens();
        let words = changes.iter().map(|change| (self.token_message)(s, change));
        let words: Vec<String> = words.filter(|words| !words.is_empty()).collect();
        tx.announce(words.join(". "), LiveRegion::Polite);
    }

    fn run(&self, s: &mut S, tx: &mut Tx, within: Within, input: Input<'_, K>) -> Told {
        self.tell_unseen_edit(s, tx, within, Author::App);
        let focused = self.focused(tx);
        self.transact(s, tx, within, input, focused)
    }

    fn transact(
        &self,
        s: &mut S,
        tx: &mut Tx,
        within: Within,
        input: Input<'_, K>,
        focused: bool,
    ) -> Told {
        let TriggerMenuState {
            machine, editor, ..
        } = (self.lens.split)(s).1;
        let highlighted = machine.highlighted().cloned();
        let active = machine.active_descendant().cloned();
        let hovered = matches!(input, Input::Hover(_));
        let (start, end) = editor.range();
        let text = match input {
            // These read what an argument holds, which the machine writes back, and no trigger.
            Input::Key(_) | Input::Press(_) => Cow::Borrowed(editor.text.as_str()),
            _ => masked(editor),
        };
        let field = Field {
            text: &text,
            caret: (focused && start == end).then_some(end),
            composing: editor.is_composing(),
        };
        let out = machine.apply(field, tx.clock(), input);
        let told = self.deliver(s, tx, within, out, focused);
        let machine = &(self.lens.read)(s).1.machine;
        // The keyboard takes over a row the pointer highlighted, perhaps half in view, without
        // moving the highlight, and only the active descendant changes.
        let moved = highlighted.as_ref() != machine.highlighted();
        let taken_over =
            machine.active_descendant().is_some() && active.as_ref() != machine.active_descendant();
        if let Some(key) = machine
            .highlighted()
            .filter(|_| !hovered && (moved || taken_over))
        {
            tx.scroll_into_view_in(self.keys.popup(), self.keys.row(key));
        }
        told
    }

    fn deliver(
        &self,
        s: &mut S,
        tx: &mut Tx,
        within: Within,
        out: Outcome<K>,
        focused: bool,
    ) -> Told {
        let Outcome {
            handled,
            write,
            selection,
            open,
            query,
            load,
            abort,
            submit,
            changed,
            ..
        } = out;
        if let Some(write) = write {
            (self.lens.split)(s).1.write(write.range, &write.text);
            // A choice says what its write and `on_select` did to the tokens as one message.
            if selection.is_none() {
                self.say_tokens(s, tx);
            }
        }
        if let (Some(change), Some(heard)) = (query, &self.query_change) {
            heard(s, &change, tx);
        }
        if let Some(change) = open {
            let allowed = (self.open_change.as_ref()).is_none_or(|heard| heard(s, &change, tx));
            if !allowed {
                let _ = self.transact(s, tx, within, Input::Refused, focused);
            }
        }
        if let (Some(request), Some(abort)) = (abort, &self.abort) {
            abort(s, request, tx);
        }
        if let (Some(request), Some(load)) = (load, &self.load) {
            load(s, request, tx);
        }
        if let Some(selection) = selection {
            let insertion = match &self.select {
                Some(select) => select(s, &selection, tx),
                None => Insertion::Default,
            };
            self.tell_edit(s, tx, within, Author::App);
            let _ = self.transact(s, tx, within, Input::Selected(insertion), focused);
            self.say_tokens(s, tx);
        }
        if let (true, Some(submit)) = (submit, &self.submit) {
            // The choice is said before the app sends it, and what the app's send does is unsaid.
            self.say_tokens(s, tx);
            submit(s, tx);
            let _ = (self.lens.split)(s).1.unseen_tokens();
        }
        self.mirror_open_in_overlays(s, tx, within);
        if let Some(wake) = (self.lens.read)(s).1.machine.next_wake() {
            tx.wake_at(wake);
        }
        Told { handled, changed }
    }

    fn mirror_open_in_overlays(&self, s: &mut S, tx: &Tx, within: Within) {
        let open = (self.lens.read)(s).1.machine.is_open();
        if open == (self.window.read)(s).is_open(self.keys.id()) {
            return;
        }
        let input = match open {
            true => PopupInput::Open(Opener::Input),
            false => PopupInput::Close(CloseReason::Programmatic),
        };
        let _ = popup::transact(s, tx.clock(), self.spot(within), |_, popup| {
            popup.apply(input)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LABELS: [&str; 9] = [
        "a",
        "é",
        "@Al",
        "Zoé",
        "@Émi",
        "@André",
        "@Zoé ok",
        "👩‍🚀",
        "山田",
    ];

    fn holding(before: &str, labels: &[&str], after: &str) -> TextEdit {
        let mut editor = TextEdit::new(before);
        for label in labels {
            editor.insert_pill("id", label);
        }
        editor.insert(after);
        editor
    }

    #[test]
    fn a_masked_label_keeps_every_offset_and_the_text_around_it() {
        let lengths = LABELS.map(str::len);
        assert!(
            (1..=7).all(|length| lengths.contains(&length)),
            "{lengths:?}"
        );
        for label in LABELS {
            let editor = holding("é ", &[label], " 山");
            let masked = masked(&editor);
            assert_eq!(masked.len(), editor.text.len(), "{label:?}");
            let token = 3..3 + label.len();
            assert_eq!(&masked[..token.start], "é ", "{label:?}");
            assert_eq!(&masked[token.end..], " 山", "{label:?}");
            let hidden = masked[token]
                .chars()
                .all(|c| matches!(c, '\0' | '\u{FFFC}'));
            assert!(hidden, "{label:?}: {masked:?}");
        }
    }

    #[test]
    fn two_tokens_side_by_side_are_both_masked() {
        let editor = holding("", &["@Ada", "@Bo"], " x");
        assert_eq!(editor.text, "@Ada@Bo x");
        assert_eq!(masked(&editor), "\0\u{FFFC}\u{FFFC} x");
    }

    #[test]
    fn text_with_no_token_is_borrowed_as_it_is() {
        let editor = TextEdit::new("hi @Ada");
        assert!(matches!(masked(&editor), Cow::Borrowed("hi @Ada")));
    }
}
