use std::borrow::Cow;
use std::fmt::{Debug, Display};
use std::hash::Hash;
use std::num::NonZeroUsize;
use std::ops::Range;
use std::rc::Rc;

use rune::{
    AutoComplete, Cx, El, HasPopup, Key, KeyEvent, Keybind, LiveRegion, PointerEvent, ScrollSpec,
    TextEdit, TextStyle, Transition, Tx, col, text, text_input,
};
use ui_behaviors::command::{Action, Command as Machine, Commands, Input, Outcome, Reason};
use ui_behaviors::overlay::{Overlays, Within};
use ui_behaviors::popup::{CloseReason, Input as PopupInput, Opener, PopupKind, PopupPolicy};
use ui_behaviors::{Announcement, Effect, ListTarget, RowKind};

use crate::dialog::Dialog;
use crate::keys::{self, Keys};
use crate::layer::{Layer, OnKey, Window};
use crate::lens::Lens;
use crate::popup::TriggerView;
use crate::row::{self, Mounted, Places, RowView};
use crate::r#virtual::RowHeight;

const PAGE: NonZeroUsize = NonZeroUsize::new(10).unwrap();

type Decorate<S> = Rc<dyn Fn(&S, El) -> El>;
type RenderPart<S> = Rc<dyn Fn(&S) -> El>;
type RenderRow<S, K> = Rc<dyn for<'a> Fn(&S, &CommandRow<'a, K>) -> El>;
type OnAction<S, K> = Rc<dyn Fn(&mut S, K, &mut Tx) -> Ran>;
type OnHighlight<S, K> = Rc<dyn Fn(&mut S, Option<K>, Reason, &mut Tx)>;
type OnQuery<S> = Rc<dyn Fn(&mut S, &str, Reason, &mut Tx)>;
type OnPages<S, K> = Rc<dyn Fn(&mut S, Vec<K>, Reason, &mut Tx)>;

/// What the app stores for one command list: the pure
/// [`ui_behaviors::Command`](ui_behaviors::command::Command) and the field's editor.
#[derive(Clone, Debug)]
pub struct CommandState<K> {
    machine: Machine<K>,
    editor: TextEdit,
}

impl<K: Clone + Eq + Hash + Debug> CommandState<K> {
    /// The field starts with the machine's text.
    pub fn new(machine: Machine<K>) -> Self {
        let editor = TextEdit::new(machine.query());
        CommandState { machine, editor }
    }

    /// The search text.
    pub fn query(&self) -> &str {
        self.machine.query()
    }

    /// The stack of open pages, from the first opened to the current one.
    pub fn pages(&self) -> impl Iterator<Item = &K> {
        self.machine.pages()
    }

    /// The highlighted command.
    pub fn highlighted(&self) -> Option<&K> {
        self.machine.highlighted()
    }

    /// Whether the app's action for this command still runs.
    pub fn is_pending(&self, key: &K) -> bool {
        self.machine.is_pending(key)
    }

    /// The command whose action failed last, until it runs again.
    pub fn failed(&self) -> Option<&K> {
        self.machine.failed()
    }
}

/// What the app's action did, returned from [`Command::on_action`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ran {
    /// The action is done.
    Done,
    /// The action runs on. The command reads busy and disabled, and runs nothing, until the app
    /// dispatches [`Action::Finished`] for it.
    Pending,
}

/// One command as the kit draws it.
#[non_exhaustive]
pub struct CommandRow<'a, K> {
    /// The row's place among the rows listed now, from 0, group headers and separators
    /// included.
    pub index: usize,
    /// The row's key.
    pub key: &'a K,
    /// Its label. The adapter already sets it as the row's accessible name.
    pub label: Cow<'a, str>,
    /// What the row is. The adapter reads group headers and separators as the
    /// [crate docs](crate#group-headers-and-separators) say.
    pub kind: RowKind,
    /// The command is highlighted: Enter runs it. Paint it, since focus stays in the field.
    pub highlighted: bool,
    /// The command can't run: disabled, or its action still runs.
    pub disabled: bool,
    /// The command's action still runs, vercel's `pending`.
    pub pending: bool,
    /// The command's last action failed, vercel's `error`, until it runs again.
    pub failed: bool,
    /// The parts of `label` the text matched, for the kit to mark: byte ranges in order on
    /// character boundaries.
    pub matched: &'a [Range<usize>],
    /// The command's shortcut as this platform writes it (`⌘P`, `Ctrl+P`), vercel's
    /// `CommandShortcut`. The adapter already gives it to assistive technology.
    pub shortcut: Option<String>,
}

/// The command list's parts, each already wired, for the kit to lay out.
#[non_exhaustive]
pub struct CommandParts {
    /// The search field, the `combobox`, already keyed, named and wired.
    pub field: El,
    /// The always-open `listbox` of commands, named as the field.
    pub list: El,
    /// The empty message, a polite `status`, while no command is listed and the app gave one.
    pub empty: Option<El>,
}

/// A command list over the rows `C` in the app's root state `S`, its state a [`CommandState`]
/// the app stores: a search field over an always-open list of commands, vercel's `Command`. A
/// cheap descriptor: build it where needed, in `view`, in the app's `poll` and in its
/// `rt.on_key`.
///
/// The field is a `combobox` named as [`Command::view`] says, always expanded, with
/// `autoComplete` `list`, controlling the list. The list is a `listbox` with the same name, as
/// vercel names it by the field and never by the text. Focus stays in the field: the
/// highlighted command is its `active_descendant` and reads selected, options take no focus,
/// and a press on one leaves focus in the field. The keys in the field and the rest of the
/// behavior are the machine's, as [`ui_behaviors::command`] says. Escape the machine leaves
/// goes to the field's level, as [`Layer::field`] sends it, so it closes a dialog the list sits
/// in. Do not pass the field through [`Layer::field`] yourself.
///
/// A group header's commands sit in a `group` it names, or after a `heading` with
/// [`Command::virtual_rows`], and a separator is never read. A pending command reads busy and
/// disabled. A command with a shortcut gives its keys to assistive technology, as vercel's
/// `aria-keyshortcuts`.
///
/// The app runs [`Command::poll`] from its one `poll`, every frame, through
/// [`Window::poll_with`]: it says the count half a second after the text changes, "No results"
/// for none unless the app gave an empty message, and "Loading" once a command has run for a
/// second, vercel's default words. The app's `rt.on_key` runs [`Command::on_key`], which runs
/// the command whose shortcut is pressed while the list is in the view and no modal is open
/// above it, whatever page or text hides the command. A shortcut that is Enter with ⌘, Control or
/// Alt, such as `mod+enter`, also runs from the list's own field, in place of the highlighted
/// command. A modified Enter no enabled command has for its shortcut runs the highlighted one,
/// as in vercel.
///
/// Differences from vercel's command at `35162ea`, past the machine's:
///
/// - The words are fixed. Vercel's `announcement` and `pendingAnnouncement` let the app word
///   them.
/// - Shortcuts run from the app's `rt.on_key`, the only handler Rune runs for keys no element
///   takes. A key an element takes first, such as Control with a letter that a focused field
///   on macOS binds, or any Enter in a field other than the list's own, never runs a command.
/// - The pointer highlights what it moves onto, touch included. Vercel leaves touch out.
/// - The empty message is a part of its own the kit lays out, as vercel's `CommandEmpty`, and
///   the list has no status part.
/// - Escape that the list and its level leave blurs the field, as in any Rune field. A browser
///   leaves focus in the input.
pub struct Command<S, C: Commands + ?Sized> {
    wiring: Wiring<S, C>,
    style: TextStyle,
    field: Decorate<S>,
    surface: RenderPart<S>,
    render: RenderRow<S, C::Key>,
    group: row::Group<S>,
    empty: Option<RenderPart<S>>,
    rows: Mount,
}

#[derive(Clone, Copy)]
enum Mount {
    All,
    Virtual(RowHeight),
}

struct Wiring<S, C: Commands + ?Sized> {
    keys: Keys,
    window: Window<S>,
    lens: Lens<S, C, CommandState<C::Key>>,
    action: Option<OnAction<S, C::Key>>,
    highlight: Option<OnHighlight<S, C::Key>>,
    query: Option<OnQuery<S>>,
    pages: Option<OnPages<S, C::Key>>,
    empty_message: bool,
}

impl<S, C: Commands + ?Sized> Clone for Wiring<S, C> {
    fn clone(&self) -> Self {
        Wiring {
            keys: self.keys,
            window: self.window,
            lens: self.lens,
            action: self.action.clone(),
            highlight: self.highlight.clone(),
            query: self.query.clone(),
            pages: self.pages.clone(),
            empty_message: self.empty_message,
        }
    }
}

impl<S: 'static, C> Command<S, C>
where
    C: Commands + ?Sized + 'static,
    C::Key: Display + 'static,
{
    /// `scope` keys the field and prefixes every other part's key; unique in the window.
    pub fn new(
        scope: &'static str,
        window: Window<S>,
        lens: Lens<S, C, CommandState<C::Key>>,
    ) -> Self {
        Command {
            wiring: Wiring {
                keys: Keys::new(scope),
                window,
                lens,
                action: None,
                highlight: None,
                query: None,
                pages: None,
                empty_message: false,
            },
            style: TextStyle::new(14.0, 400.0),
            field: Rc::new(|_, field| field),
            surface: Rc::new(|_| col()),
            render: Rc::new(|_, row| text(row.label.to_string())),
            group: row::full_width(),
            empty: None,
            rows: Mount::All,
        }
    }

    /// The kit's field: it sizes and paints the text input it is handed. The adapter adds its
    /// key, name, states and handlers afterwards.
    pub fn field(mut self, decorate: impl Fn(&S, El) -> El + 'static) -> Self {
        self.field = Rc::new(decorate);
        self
    }

    /// The field's text style. Default: 14 points, regular.
    pub fn text_style(mut self, style: TextStyle) -> Self {
        self.style = style;
        self
    }

    /// The kit's list box (fill, padding, maximum height); the commands go inside it and it
    /// scrolls. Default: a plain column.
    pub fn surface(mut self, render: impl Fn(&S) -> El + 'static) -> Self {
        self.surface = Rc::new(render);
        self
    }

    /// The kit's visuals for one row. Default: the label as text, unmarked.
    pub fn row(mut self, render: impl Fn(&S, &CommandRow<'_, C::Key>) -> El + 'static) -> Self {
        self.render = Rc::new(render);
        self
    }

    /// The kit's box around one group's header and commands. Default: a column as wide as the
    /// list. With [`Command::virtual_rows`] the list builds no group and this box goes unused.
    pub fn group(mut self, render: impl Fn(&S) -> El + 'static) -> Self {
        self.group = Rc::new(render);
        self
    }

    /// The empty message, vercel's `CommandEmpty`, such as "No results found.": a polite
    /// `status` while no command is listed, so a screen reader says it as it appears. With it
    /// the poll says no "No results", so the descriptor the app's poll builds needs it too.
    pub fn empty_message(mut self, render: impl Fn(&S) -> El + 'static) -> Self {
        self.empty = Some(Rc::new(render));
        self.wiring.empty_message = true;
        self
    }

    /// Build only the rows near the list's viewport, each `height` tall, for long lists. The
    /// surface needs a bounded height to scroll in. The highlighted command is read from a copy
    /// that is always built, as [`Combobox::virtual_rows`](crate::Combobox::virtual_rows) does.
    pub fn virtual_rows(mut self, height: RowHeight) -> Self {
        self.rows = Mount::Virtual(height);
        self
    }

    /// Runs the app's action for a command that opens no page: Enter, a press, its shortcut or
    /// [`Action::Run`]. Return [`Ran::Pending`] for an action that runs on, and dispatch
    /// [`Action::Finished`] once it ends.
    pub fn on_action(mut self, action: impl Fn(&mut S, C::Key, &mut Tx) -> Ran + 'static) -> Self {
        self.wiring.action = Some(Rc::new(action));
        self
    }

    /// Called with the highlighted command and why, each time it changes, vercel's
    /// `onValueChange`. Not called for the default the list picks with nothing highlighted.
    pub fn on_highlight(
        mut self,
        change: impl Fn(&mut S, Option<C::Key>, Reason, &mut Tx) + 'static,
    ) -> Self {
        self.wiring.highlight = Some(Rc::new(change));
        self
    }

    /// Called with the text and why, each time it changes, vercel's `onQueryChange`. An app that
    /// filters its own rows ([`Filter::Off`](ui_behaviors::command::Filter::Off)) refilters here.
    pub fn on_query_change(
        mut self,
        change: impl Fn(&mut S, &str, Reason, &mut Tx) + 'static,
    ) -> Self {
        self.wiring.query = Some(Rc::new(change));
        self
    }

    /// Called with the stack of pages and why, each time it changes, vercel's `onPagesChange`.
    pub fn on_pages_change(
        mut self,
        change: impl Fn(&mut S, Vec<C::Key>, Reason, &mut Tx) + 'static,
    ) -> Self {
        self.wiring.pages = Some(Rc::new(change));
        self
    }

    /// The command list, to place in the page or in a dialog's content: what `layout` makes of
    /// the parts. `name` names the field and the list, as vercel's `aria-label` on the input.
    /// Lists the rows once and builds every listed row, or with [`Command::virtual_rows`] the
    /// rows in view. Listing also finds the opener of each page on the stack with
    /// [`Collection::index_of`](ui_behaviors::Collection::index_of): O(rows + pages × index_of),
    /// O(rows × (pages + 1)) with its default scan.
    pub fn view(
        &self,
        s: &S,
        name: &str,
        layer: &mut Layer<S>,
        layout: impl FnOnce(CommandParts) -> El,
    ) -> El {
        let wiring = &self.wiring;
        let keys = wiring.keys;
        layer.site(keys.owner(), false);
        let level_key = layer.field_handler();
        let (rows, state) = (wiring.lens.read)(s);
        let view = Rc::new(state.machine.presentation(rows));
        let lens = wiring.lens;
        let (on_change, on_key) = (wiring.clone(), wiring.clone());
        let field = (self.field)(s, text_input(&state.editor, self.style).single_line())
            .key(keys.owner())
            .role("combobox")
            .label(name.to_owned())
            .expanded(true)
            .has_popup(HasPopup::Listbox)
            .controls(keys.popup())
            .auto_complete(AutoComplete::List)
            .on_edit(move |s: &mut S| &mut (lens.split)(s).1.editor)
            .on_input_change(move |s: &mut S, tx: &mut Tx| on_change.edited(s, tx))
            .on_input_key(keys::shows_ring(
                move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                    on_key.field_key(s, ev, tx, &level_key)
                },
            ));
        let descendant = view.highlighted().map(|index| match self.rows {
            Mount::All => keys.row(view.key(index)),
            Mount::Virtual(_) => keys.pinned_option(view.key(index)),
        });
        let field = match descendant {
            Some(key) => field.active_descendant(key),
            None => field,
        };
        let listed = (0..view.len()).any(|index| view.row_kind(index) == RowKind::Choice);
        let empty = (self.empty.as_ref())
            .filter(|_| !listed)
            .map(|render| render(s).key(keys.part("empty")).role("status"));
        layout(CommandParts {
            field,
            list: self.list(s, &view, name),
            empty,
        })
    }

    fn list(
        &self,
        s: &S,
        view: &Rc<ui_behaviors::command::Presentation<C::Key>>,
        name: &str,
    ) -> El {
        let keys = self.wiring.keys;
        let option = option_builder(
            self.wiring.clone(),
            self.render.clone(),
            view.clone(),
            matches!(self.rows, Mount::Virtual(_)),
        );
        let surface = (self.surface)(s)
            .key(keys.popup())
            .role("listbox")
            .label(name.to_owned())
            .focus_group()
            .preserve_focus_on_press(true)
            .instant_changes()
            .on_background_press(|_: &mut S| {})
            .scroll(ScrollSpec {
                stick_bottom: false,
            });
        match self.rows {
            Mount::All => {
                let (rows, _) = (self.wiring.lens.read)(s);
                let built = (0..view.len()).map(|index| {
                    let label = rows.label(view.source_index(index));
                    let (kind, key) = (view.row_kind(index), view.key(index));
                    Mounted::of(kind, key, &label, option(s, index))
                });
                let listed = row::in_groups(keys, || (self.group)(s), built.collect::<Vec<_>>());
                surface.children(listed)
            }
            Mount::Virtual(height) => surface.child(
                crate::combobox::virtual_rows_with_a_pinned_copy_of_the_highlight(
                    s,
                    keys,
                    view,
                    height.points(),
                    option,
                ),
            ),
        }
    }

    /// Call from the app's one `poll`, every frame, through [`Window::poll_with`]. It reads text
    /// an input method committed, settles the highlight on rows the app changed, and says what
    /// is due. Returns whether state changed. Lists the rows once, twice for committed text, as
    /// [`Command::view`] does: O(rows + pages × index_of).
    pub fn poll(&self, s: &mut S, now: f64, tx: &mut Tx) -> bool {
        let wiring = &self.wiring;
        let state = (wiring.lens.read)(s).1;
        let composed = !state.editor.is_composing() && state.editor.text != state.machine.query();
        let mut changed = false;
        if composed {
            let text = state.editor.text.clone();
            changed |= wiring.transact(s, tx, now, Input::Edited(text)).changed;
        }
        changed |= wiring.transact(s, tx, now, Input::Synchronize).changed;
        changed
    }

    /// For the app's `rt.on_key`: runs the enabled command whose shortcut ([`Commands::shortcut`],
    /// parsed as a [`Keybind`]) the key is, whatever page or text hides it, while the list was in
    /// the last view and no modal is open above it. A held key runs it once. Returns whether it
    /// took the key. Reads every row's shortcut, walks the open popups, and runs one input of
    /// the machine, which lists the rows as [`Command::view`] does and looks through the pending
    /// commands, those whose rows left included: O(rows + pages × index_of + pending + popups²).
    pub fn on_key(&self, s: &mut S, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let wiring = &self.wiring;
        let overlays = (wiring.window.read)(s);
        let Some(site) = overlays.site(wiring.keys.owner()) else {
            return false;
        };
        if tx.key_repeat() || !no_modal_above(overlays, site.within) {
            return false;
        }
        match wiring.claimed(s, ev, tx) {
            Some(key) => wiring.shortcut(s, key, tx),
            None => false,
        }
    }

    /// For a Rune handler of the app's: highlight, set the text, open or close a page, run a
    /// command, and say when a command's action ends ([`Action::Finished`]). One input of the
    /// machine, as [`ui_behaviors::command`] says: O(rows + pages × index_of + pending), the
    /// rows listed as [`Command::view`] lists them.
    pub fn dispatch(&self, s: &mut S, action: Action<C::Key>, tx: &mut Tx) {
        let _ = self
            .wiring
            .transact(s, tx, tx.clock(), Input::Action(action));
    }
}

fn option_builder<S: 'static, C>(
    wiring: Wiring<S, C>,
    render: RenderRow<S, C::Key>,
    view: Rc<ui_behaviors::command::Presentation<C::Key>>,
    headings: bool,
) -> impl Fn(&S, usize) -> El + 'static
where
    C: Commands + ?Sized + 'static,
    C::Key: Display + 'static,
{
    let places = Places::of(view.len(), |index| view.row_kind(index));
    move |s: &S, index: usize| {
        let (rows, state) = (wiring.lens.read)(s);
        let key = view.key(index);
        let source = view.source_index(index);
        let pending = state.machine.is_pending(key);
        let shortcut = rows.shortcut(source);
        let shortcut = shortcut.and_then(|spec| spec.parse::<Keybind>().ok());
        let shortcut = shortcut
            .map(|keybind| keybind.label())
            .filter(|label| !label.is_empty());
        let kind = view.row_kind(index);
        let row = RowView {
            index,
            key,
            label: rows.label(source),
            kind,
            selected: view.is_selected(index),
            active: view.highlighted() == Some(index),
            disabled: view.disabled(index) || pending,
            matched: view.matched(index),
        };
        let command = CommandRow {
            index,
            key,
            label: row.label.clone(),
            kind,
            highlighted: row.active,
            disabled: row.disabled,
            pending,
            failed: state.machine.failed() == Some(key),
            matched: row.matched,
            shortcut: shortcut.clone(),
        };
        let visuals = render(s, &command);
        let option = match kind {
            RowKind::Choice => row::option(visuals, wiring.keys, &row, &places).busy(pending),
            RowKind::GroupHeader if headings => row::heading(visuals, wiring.keys, &row),
            RowKind::GroupHeader | RowKind::Separator => row::hidden(visuals, wiring.keys, &row),
        };
        let option = match shortcut {
            Some(label) if kind == RowKind::Choice => option.shortcut_hint(label),
            _ => option,
        };
        let option = option.focusable(false);
        if kind != RowKind::Choice || view.disabled(index) {
            return option;
        }
        let (on_move, on_press) = (wiring.clone(), wiring.clone());
        let (moved_over, pressed) = (key.clone(), key.clone());
        option
            .on_pointer_move_local(move |s: &mut S, _: PointerEvent, tx: &mut Tx| {
                let told = on_move.transact(s, tx, tx.clock(), Input::Hover(moved_over.clone()));
                if !told.changed {
                    tx.live_only();
                }
            })
            .on_press(move |s: &mut S, tx: &mut Tx| {
                let _ = on_press.transact(s, tx, tx.clock(), Input::Press(pressed.clone()));
            })
    }
}

struct Told {
    handled: bool,
    changed: bool,
}

impl<S: 'static, C> Wiring<S, C>
where
    C: Commands + ?Sized,
    C::Key: Display,
{
    fn edited(&self, s: &mut S, tx: &mut Tx) {
        let state = (self.lens.read)(s).1;
        if state.editor.is_composing() {
            return;
        }
        let text = state.editor.text.clone();
        let _ = self.transact(s, tx, tx.clock(), Input::Edited(text));
    }

    /// The enabled command whose shortcut the key is. Reads every row's shortcut: O(rows).
    fn claimed(&self, s: &S, ev: &KeyEvent, tx: &Tx) -> Option<C::Key> {
        let (rows, _) = (self.lens.read)(s);
        let claims = |&index: &usize| {
            let shortcut = rows.shortcut(index);
            let keybind = shortcut.and_then(|spec| spec.parse::<Keybind>().ok());
            rows.row_kind(index) == RowKind::Choice
                && !rows.disabled(index)
                && keybind.is_some_and(|keybind| keybind.matches_tx(ev, tx))
        };
        (0..rows.len()).find(claims).map(|index| rows.key(index))
    }

    fn shortcut(&self, s: &mut S, key: C::Key, tx: &mut Tx) -> bool {
        let input = Input::Shortcut(key);
        self.transact(s, tx, tx.clock(), input).handled
    }

    fn field_key(&self, s: &mut S, ev: &KeyEvent, tx: &mut Tx, level_key: &OnKey<S>) -> bool {
        // Rune's editor takes every Enter, so a shortcut made of one never reaches
        // [`Command::on_key`] from the field.
        let chord = ev.mods.alt || ev.mods.cmd || ev.mods.ctrl || ev.mods.logo;
        if ev.key == Key::Enter
            && chord
            && let Some(key) = self.claimed(s, ev, tx)
        {
            return tx.key_repeat() || self.shortcut(s, key, tx);
        }
        let composing = (self.lens.read)(s).1.editor.is_composing();
        let Some(press) = keys::press(ev, tx) else {
            return false;
        };
        let input = Input::Key {
            press,
            composing,
            page: PAGE,
        };
        if self.transact(s, tx, tx.clock(), input).handled {
            return true;
        }
        ev.key == Key::Escape && !composing && level_key(s, ev, tx)
    }

    fn transact(&self, s: &mut S, tx: &mut Tx, now: f64, input: Input<'_, C::Key>) -> Told {
        let (rows, state) = (self.lens.split)(s);
        let out = state.machine.apply(rows, now, input);
        self.deliver(s, tx, now, out)
    }

    fn deliver(&self, s: &mut S, tx: &mut Tx, now: f64, out: Outcome<C::Key>) -> Told {
        let keys = self.keys;
        let state = (self.lens.split)(s).1;
        if let Some(text) = out.editor {
            state.editor.replace_text(text);
        }
        for effect in out.effects {
            match effect {
                Effect::Reveal {
                    target: ListTarget::Item(key),
                } => tx.scroll_into_view_in(keys.popup(), keys.row(&key)),
                Effect::Announce(Announcement::ResultCount(count)) => {
                    self.say_count(tx, count.get())
                }
                Effect::Announce(Announcement::NoResults) => self.say_count(tx, 0),
                Effect::Announce(Announcement::Pending) => {
                    tx.announce("Loading", LiveRegion::Polite)
                }
                _ => {}
            }
        }
        if let (Some(reason), Some(change)) = (out.highlight, &self.highlight) {
            let key = (self.lens.read)(s).1.machine.highlighted().cloned();
            change(s, key, reason, tx);
        }
        if let (Some(reason), Some(change)) = (out.query, &self.query) {
            let query = (self.lens.read)(s).1.machine.query().to_owned();
            change(s, &query, reason, tx);
        }
        if let (Some(reason), Some(change)) = (out.pages, &self.pages) {
            let pages = (self.lens.read)(s).1.machine.pages().cloned().collect();
            change(s, pages, reason, tx);
        }
        if let (Some(key), Some(action)) = (out.run, &self.action)
            && action(s, key.clone(), tx) == Ran::Pending
        {
            let (rows, state) = (self.lens.split)(s);
            let _ = state
                .machine
                .apply(rows, now, Input::Action(Action::Started(key)));
        }
        if let Some(wake) = (self.lens.read)(s).1.machine.next_wake() {
            tx.wake_at(wake);
        }
        Told {
            handled: out.handled,
            changed: out.changed,
        }
    }

    fn say_count(&self, tx: &mut Tx, count: usize) {
        let words = match count {
            0 if self.empty_message => return,
            0 => "No results".to_owned(),
            1 => "1 result".to_owned(),
            count => format!("{count} results"),
        };
        tx.announce(words, LiveRegion::Polite)
    }
}

fn no_modal_above(overlays: &Overlays, within: Within) -> bool {
    let opened: Vec<_> = overlays.opened().collect();
    let any_policy = PopupPolicy::preset(PopupKind::Dialog);
    let modal = |id| overlays.popup(id, any_policy).policy().is_modal();
    let Some(&(top, _)) = opened.iter().rev().find(|(id, _)| modal(*id)) else {
        return true;
    };
    let mut at = within.parent();
    while let Some(id) = at {
        if id == top {
            return true;
        }
        at = opened
            .iter()
            .find(|(open, _)| *open == id)
            .and_then(|(_, from)| from.parent());
    }
    false
}

/// A command palette: a modal [`Dialog`] that a window-level shortcut opens, vercel's command
/// in a dialog whose trigger has `shortcut="mod+k"`. Its content holds a [`Command`] list. A
/// cheap descriptor: build it where needed, in `view` and in the app's `rt.on_key`.
///
/// It is the dialog in every other way: its trigger button, its title, its trap, Escape and an
/// outside press closing it. The trigger gives the shortcut to assistive technology, as
/// vercel's `aria-keyshortcuts`. [`CommandPalette::on_key`] opens it from the app's
/// `rt.on_key`, while the view builds the palette and no modal is open: a modal pauses the
/// page's shortcuts, as vercel's do, and the open palette is one. A palette the view leaves out
/// takes no shortcut, and one left out while open closes on the next frame, when the layer
/// reports the view's triggers, as any popup whose trigger leaves the view does. Focus opens on
/// the first Tab stop of its content, the command's field when it comes first. On close focus
/// goes back where it was before the palette opened: the trigger after a press on it, the
/// control that had focus when the shortcut opened it.
///
/// Differences from vercel's dialog at `35162ea`:
///
/// - Focus goes back where it was. Vercel's goes back to the trigger, whose shortcut presses it.
/// - The shortcut is the app's to pass to `rt.on_key`, the only handler Rune runs for keys no
///   element takes, so a key a focused element takes first never opens it.
pub struct CommandPalette<S> {
    dialog: Dialog<S>,
    window: Window<S>,
    shortcut: Keybind,
}

impl<S: 'static> CommandPalette<S> {
    /// `scope` keys the trigger and prefixes the dialog's keys; unique in the window. `shortcut`
    /// opens it, such as `Keybind::new("mod+k")`.
    pub fn new(scope: &'static str, window: Window<S>, shortcut: Keybind) -> Self {
        CommandPalette {
            dialog: Dialog::new(scope, window).returns_focus_where_it_was(),
            window,
            shortcut,
        }
    }

    /// The kit's trigger, as [`Dialog::trigger`].
    pub fn trigger(mut self, render: impl Fn(&S, &TriggerView<'_>) -> El + 'static) -> Self {
        self.dialog = self.dialog.trigger(render);
        self
    }

    /// The kit's dialog box, as [`Dialog::surface`].
    pub fn surface(mut self, render: impl Fn(&S) -> El + 'static) -> Self {
        self.dialog = self.dialog.surface(render);
        self
    }

    /// The dialog's motion, as [`Dialog::transition`].
    pub fn transition(mut self, transition: Transition) -> Self {
        self.dialog = self.dialog.transition(transition);
        self
    }

    /// The trigger, to place in the page. While open, the dialog goes into `layer`, its content
    /// built by `content` with the dialog's own level, which marks its title with
    /// [`Layer::title`].
    pub fn view(
        &self,
        s: &S,
        cx: &mut Cx<S>,
        name: &str,
        layer: &mut Layer<S>,
        content: impl FnOnce(&S, &mut Cx<S>, &mut Layer<S>) -> El,
    ) -> El {
        let trigger = self.dialog.view(s, cx, name, layer, content);
        trigger.shortcut_hint(self.shortcut.label())
    }

    /// For the app's `rt.on_key`: opens the palette on its shortcut while it is closed, the last
    /// view built it, and no modal is open above its trigger's level. A held key opens it once.
    /// Returns whether it took the key. Walks the open popups: O(popups²) at worst, a handful in
    /// practice.
    pub fn on_key(&self, s: &mut S, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if tx.key_repeat() || !self.shortcut.matches_tx(ev, tx) {
            return false;
        }
        let overlays = (self.window.read)(s);
        let Some(site) = overlays.site(self.dialog.keys().owner()) else {
            return false;
        };
        if overlays.is_open(self.dialog.keys().id()) || !no_modal_above(overlays, site.within) {
            return false;
        }
        self.dialog
            .dispatch(s, PopupInput::Open(Opener::Programmatic), tx);
        true
    }

    /// Closes the palette, as an app does after a command runs.
    pub fn close(&self, s: &mut S, tx: &mut Tx) {
        let close = PopupInput::Close(CloseReason::Programmatic);
        self.dialog.dispatch(s, close, tx);
    }

    /// Whether the palette is open.
    pub fn is_open(&self, s: &S) -> bool {
        (self.window.read)(s).is_open(self.dialog.keys().id())
    }
}
