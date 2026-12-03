use std::borrow::Cow;
use std::fmt::{Debug, Display};
use std::hash::Hash;
use std::num::NonZeroUsize;
use std::rc::Rc;

use rune::{
    AutoComplete, Cx, El, GrowthSpec, HasPopup, Key, KeyEvent, LiveRegion, PointerButton,
    PointerEvent, ScrollSpec, TextEdit, TextStyle, Transition, Tx, col, el, text, text_input,
};
use ui_behaviors::async_options::{Status, javascript_trim};
use ui_behaviors::combobox::{
    Action, EditKind, EditorWrite, Field, Input, InvalidValue, ObservedEdit, Outcome, Presentation,
    Value, ValueChange, ValueRef,
};
use ui_behaviors::overlay::{PopupId, Within};
use ui_behaviors::popup::Session;
use ui_behaviors::{Announcement, Collection, Combobox as Machine, Effect, ListTarget, RowKind};

use crate::keys::{self, Keys};
use crate::layer::{Layer, OnKey, Window};
use crate::lens::Lens;
use crate::messages::{Messages, ReadStatus};
use crate::popup::{self, Placement, Spot};
use crate::row::{self, Mounted, Places, Render, RowView};
use crate::r#virtual::RowHeight;

const PAGE: NonZeroUsize = NonZeroUsize::new(10).unwrap();

type OnChange<S, K> = Rc<dyn Fn(&mut S, Value<K>, &mut Tx)>;
type OnQueryChange<S> = Rc<dyn Fn(&mut S, &str, &mut Tx)>;
type Decorate<S> = Rc<dyn Fn(&S, El) -> El>;
type RenderTrigger<S> = Rc<dyn Fn(&S, bool) -> El>;
type RenderPart<S> = Rc<dyn Fn(&S) -> El>;

/// What the app stores for one combobox: the pure [`ui_behaviors::Combobox`] and the field's
/// editor.
#[derive(Clone, Debug)]
pub struct ComboboxState<K> {
    machine: Machine<K>,
    editor: TextEdit,
    unseen_edit: Option<UnseenEdit>,
    before_next_change: FieldBefore,
    /// A primary button went down on the field since the last poll.
    pressed_on_field: bool,
    announcer_owes: Owed,
}

/// What vercel's `announceResults` still has to say for rows the app loads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Owed {
    Nothing,
    ResultsForTypedText,
    CountOnceLoadingSaidLands,
}

/// Marks combobox `.0`'s field, for its hit test.
struct TheField(PopupId);

#[derive(Clone, Copy, Debug)]
struct UnseenEdit {
    session: Session,
    kind: EditKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct FieldBefore {
    text: String,
    selected: (usize, usize),
}

impl<K: Clone + Eq + Hash + Debug> ComboboxState<K> {
    /// The field starts with the value's text.
    pub fn new(machine: Machine<K>) -> Self {
        let editor = TextEdit::new(machine.query());
        let before_next_change = FieldBefore {
            text: editor.text.clone(),
            selected: editor.range(),
        };
        ComboboxState {
            machine,
            editor,
            unseen_edit: None,
            before_next_change,
            pressed_on_field: false,
            announcer_owes: Owed::Nothing,
        }
    }

    /// The committed value, not the text being typed.
    pub fn value(&self) -> ValueRef<'_, K> {
        self.machine.value()
    }

    /// The text that filters the list: what was typed since the list last closed, a choice,
    /// a clear or a value the app set, else empty. An app that filters its own rows
    /// ([`Filter::Off`](ui_behaviors::combobox::Filter::Off)) filters by this.
    pub fn filter_query(&self) -> &str {
        self.machine.filter_query()
    }

    /// Whether it is disabled. Disabling, by
    /// [`Action::SetDisabled`](ui_behaviors::combobox::Action::SetDisabled), closes the list,
    /// and the field reads as disabled.
    pub fn disabled(&self) -> bool {
        self.machine.disabled()
    }

    /// Rune reaches the editor only through here: before each edit, and once more after it
    /// before that edit's change callback. So an access that finds the text unchanged
    /// brings the selection the next change will find, and one that finds it changed is
    /// left for the callback to read against.
    fn editor_as_rune_reaches_it(&mut self) -> &mut TextEdit {
        if self.editor.text == self.before_next_change.text {
            self.before_next_change.selected = self.editor.range();
        }
        &mut self.editor
    }

    fn field_is_now_before_the_next_change(&mut self) {
        self.before_next_change = FieldBefore {
            text: self.editor.text.clone(),
            selected: self.editor.range(),
        };
    }

    fn write(&mut self, write: EditorWrite) {
        match write {
            EditorWrite::Committed(text) => self.editor.replace_text(text),
            EditorWrite::Draft { typed, suffix } => {
                let end_of_typed = typed.len();
                self.editor.replace_text(typed + &suffix);
                self.editor
                    .set_selection(end_of_typed, end_of_typed + suffix.len());
                self.editor.mark_edited();
            }
        }
        self.field_is_now_before_the_next_change();
    }
}

/// The combobox's parts, each already wired, for the kit to lay out. A part the kit leaves
/// out is not mounted: a combobox needs no trigger and no clear button.
#[non_exhaustive]
pub struct ComboboxParts {
    /// The visible label. The combobox, its field and its list are named by it, so it has to
    /// be placed. A press on it opens the list.
    pub label: El,
    /// The text field, the `combobox` itself, already keyed, named and wired.
    pub field: El,
    /// Opens and closes the list. Hidden from assistive technology, which expands the
    /// combobox itself.
    pub trigger: El,
    /// Empties the text and the value.
    pub clear: El,
}

/// An editable combobox over the rows `C` in the app's root state `S`, its state a
/// [`ComboboxState`] the app stores. A cheap descriptor: build it where needed, in `view`
/// and in the app's `poll`.
///
/// The view is a box around a text field, and the field is the `combobox`: it is named by
/// the label, says whether it is expanded, and controls the list. While open, a non-modal
/// `listbox` anchored to the box goes into the [`Layer`]. Focus never leaves the field: the highlighted
/// option is its `active_descendant`, options take no focus, and a press on one keeps the
/// field focused. Typing filters and opens the list. Down and Up open it on the first and
/// last option, Alt+Down on none. While it is open the arrows wrap, PageUp and PageDown stop
/// at the ends, Enter commits, Escape and Alt+Up close, and Tab closes and moves on. Home,
/// End and Space stay the field's. While it is closed Enter is the field's and Escape goes
/// to the field's level, as [`Layer::field`] sends it, so it closes a dialog the combobox
/// sits in. Do not pass the field through [`Layer::field`] yourself.
///
/// Enter with nothing highlighted commits the option the field's text spells, a shown
/// completion included, and nothing when nothing was typed. Every close that is no commit
/// puts the text back to the value's, or, with `allow_custom_value`, makes the text the
/// value: the text as shown, except that Escape drops a completion. A press on neither the
/// box nor the list closes it too, even one that moves no focus, and focus stays in the
/// field. Closes this widget never sees (focus leaving, window blur, a dialog around it
/// closing) are settled by [`Combobox::poll`], which also opens the list for typed text and
/// for a press on the field's text. The app runs it from its
/// one `poll`, every frame, whether or not the combobox is in the view:
/// `WINDOW.poll_with(s, now, tx, &[&|s, now, tx| fruit().poll(s, now, tx)])`. An app that
/// forgets is told by [`Layer::mount`] ([`LayerError::ComboboxPollMissing`]).
///
/// The count of listed options is announced when typed text opens the list, and after that
/// whenever it changes while the list is open. An open by a key, a press or an expand shows
/// its count without saying it. No count is said while the text is empty or only spaces, as
/// vercel's announcer says none for an empty field.
///
/// A group header's options sit in a `group` it names, or after a `heading` with
/// [`Combobox::virtual_rows`], and a separator is never read, as the
/// [crate docs](crate#group-headers-and-separators) say. The filter reads options only: a header
/// shows while an option of its group is listed, and a separator only between two listed rows
/// ([`Filter`](ui_behaviors::combobox::Filter)). A fuzzy filter ranks the options within their
/// groups, and the groups by their best option. The count said leaves headers and separators
/// out.
///
/// Each option hands the kit the parts of its label the typed text matched
/// ([`RowView::matched`]), and the kit draws them as it likes. Assistive technology reads the
/// label whole.
///
/// A press on the field's text opens the list on the next frame, once the editor has placed
/// the caret and the field has focus. So does a press on the label or on the box's own
/// padding, and each leaves an open list alone. The trigger toggles it, and assistive
/// technology expands and collapses the field.
///
/// [`LayerError::ComboboxPollMissing`]: crate::LayerError::ComboboxPollMissing
pub struct Combobox<S, C: Collection + ?Sized> {
    wiring: Wiring<S, C>,
    style: TextStyle,
    field: Decorate<S>,
    surface: RenderPart<S>,
    render: Render<S, C::Key>,
    group: row::Group<S>,
    trigger: RenderTrigger<S>,
    clear: (String, RenderPart<S>),
    rows: Mount,
    placement: Placement,
    transition: Option<Transition>,
}

#[derive(Clone, Copy)]
enum Mount {
    All,
    Virtual(RowHeight),
}

struct Wiring<S, C: Collection + ?Sized> {
    keys: Keys,
    window: Window<S>,
    lens: Lens<S, C, ComboboxState<C::Key>>,
    change: Option<OnChange<S, C::Key>>,
    query_change: Option<OnQueryChange<S>>,
    status: Option<ReadStatus<S>>,
    messages: Messages<S>,
}

impl<S, C: Collection + ?Sized> Clone for Wiring<S, C> {
    fn clone(&self) -> Self {
        Wiring {
            keys: self.keys,
            window: self.window,
            lens: self.lens,
            change: self.change.clone(),
            query_change: self.query_change.clone(),
            status: self.status.clone(),
            messages: self.messages.clone(),
        }
    }
}

struct Told {
    handled: bool,
    changed: bool,
}

/// Proof that the machine has acted on every edit the field made so far. An input handed
/// over without it would be decided against a list the edit had yet to open or filter.
struct EditsSeen {
    acted_on_one: bool,
}

impl<S: 'static, C> Combobox<S, C>
where
    C: Collection + ?Sized + 'static,
    C::Key: Display + 'static,
{
    /// `scope` keys the field and prefixes every other part's key, and names the combobox in
    /// `window`'s overlays; unique in the window.
    pub fn new(
        scope: &'static str,
        window: Window<S>,
        lens: Lens<S, C, ComboboxState<C::Key>>,
    ) -> Self {
        Combobox {
            wiring: Wiring {
                keys: Keys::new(scope),
                window,
                lens,
                change: None,
                query_change: None,
                status: None,
                messages: Messages::default(),
            },
            style: TextStyle::new(14.0, 400.0),
            field: Rc::new(|_, field| field),
            surface: Rc::new(|_| col()),
            render: row::label_only(),
            group: row::full_width(),
            trigger: Rc::new(|_, open| text(if open { "▴" } else { "▾" })),
            clear: ("Clear".to_owned(), Rc::new(|_| text("×"))),
            rows: Mount::All,
            placement: Placement::default(),
            transition: None,
        }
    }

    /// The kit's field: it sizes and paints the text input it is handed. The adapter builds
    /// that input and adds its key, name, states and handlers afterwards, so the kit sets
    /// none of those.
    pub fn field(mut self, decorate: impl Fn(&S, El) -> El + 'static) -> Self {
        self.field = Rc::new(decorate);
        self
    }

    /// The field's text style. Default: 14 points, regular.
    pub fn text_style(mut self, style: TextStyle) -> Self {
        self.style = style;
        self
    }

    /// The kit's list box (fill, shadow, padding, width, maximum height); the options go
    /// inside it and it scrolls. Default: a plain column.
    ///
    /// A gap on the box spaces its options and groups. It doesn't reach the options inside a
    /// group, which take the gap of [`Combobox::group`].
    pub fn surface(mut self, render: impl Fn(&S) -> El + 'static) -> Self {
        self.surface = Rc::new(render);
        self
    }

    /// The kit's visuals for one option. `RowView::active` is the highlight, which the kit
    /// paints; `RowView::selected` is the value's option; `RowView::matched` is what the typed
    /// text matched, which the kit marks. Default: the label as text, unmarked.
    pub fn row(mut self, render: impl Fn(&S, &RowView<'_, C::Key>) -> El + 'static) -> Self {
        self.render = Rc::new(render);
        self
    }

    /// The kit's box around one group's header and options. Default: a column as wide as the
    /// list. The adapter adds the group's key, role, name and options, so the kit sets none of
    /// those. With [`virtual_rows`](Combobox::virtual_rows) the list builds no group and this
    /// box goes unused.
    ///
    /// A gap set on the [`surface`](Combobox::surface) doesn't reach the options inside a
    /// group, as a CSS flex gap doesn't reach inside a nested element. A kit that spaces its
    /// options with a gap sets the same gap here.
    pub fn group(mut self, render: impl Fn(&S) -> El + 'static) -> Self {
        self.group = Rc::new(render);
        self
    }

    /// The kit's visuals for [`ComboboxParts::trigger`], given whether the list is open.
    pub fn trigger_button(mut self, render: impl Fn(&S, bool) -> El + 'static) -> Self {
        self.trigger = Rc::new(render);
        self
    }

    /// The kit's visuals for [`ComboboxParts::clear`], and the name assistive technology
    /// reads for it. Default: "Clear".
    pub fn clear_button(mut self, name: &str, render: impl Fn(&S) -> El + 'static) -> Self {
        self.clear = (name.to_owned(), Rc::new(render));
        self
    }

    /// Build only the options near the list's viewport, each `height` tall, for long lists.
    /// The surface needs a bounded height to scroll in. PageUp and PageDown then move by the
    /// options that fit it. The highlighted option is read from a copy that is always built,
    /// and what a real screen reader says for it while it is scrolled out of view has not
    /// been checked on any platform.
    pub fn virtual_rows(mut self, height: RowHeight) -> Self {
        self.rows = Mount::Virtual(height);
        self
    }

    /// Where the list sits against the box around the field. Default: below it, start-aligned,
    /// 4 points away.
    pub fn placement(mut self, placement: Placement) -> Self {
        self.placement = placement;
        self
    }

    /// The list's motion.
    pub fn transition(mut self, transition: Transition) -> Self {
        self.transition = Some(transition);
        self
    }

    /// Called with the new value after the user changes it: a choice, a clear, emptied text,
    /// or typed text kept as the value. Not called for [`Combobox::set_value`].
    pub fn on_change(mut self, change: impl Fn(&mut S, Value<C::Key>, &mut Tx) + 'static) -> Self {
        self.wiring.change = Some(Rc::new(change));
        self
    }

    /// Called with [`ComboboxState::filter_query`] whenever it changes, before the rows are
    /// read again: an app that filters its own rows
    /// ([`Filter::Off`](ui_behaviors::combobox::Filter::Off)) refilters here, and the list, the
    /// highlight and the announced count follow the rows it leaves. Empty text asks for every
    /// row.
    pub fn on_query_change(mut self, change: impl Fn(&mut S, &str, &mut Tx) + 'static) -> Self {
        self.wiring.query_change = Some(Rc::new(change));
        self
    }

    /// Whether the rows the app loads are loading or failed, vercel's `status`. An app that
    /// loads them with [`AsyncOptions`](ui_behaviors::async_options::AsyncOptions) from
    /// [`Combobox::on_query_change`] reads its
    /// [`status`](ui_behaviors::async_options::AsyncOptions::status) here. The list reads busy
    /// while they load, as vercel's `aria-busy` does. The announcer then follows vercel's
    /// `announceResults`, whether the app or the combobox filters the rows. It speaks for
    /// typed text the open list shows, and for rows that land after it said "Loading". Typed
    /// text says the count of the rows listed, changed or not, or "Loading" while its rows
    /// load and their count once they land. It says nothing for text that
    /// [`javascript_trim`] leaves empty, nor for an appended page or a reload. The descriptor
    /// the app's poll builds needs it too, since the poll says the count.
    pub fn status(mut self, status: impl Fn(&S) -> Status + 'static) -> Self {
        self.wiring.status = Some(Rc::new(status));
        self
    }

    /// The list's status message, vercel's `ComboboxStatus`: the app's words for loading, a
    /// failure and the count, such as "Searching…" or "3 movies". It reads as a polite
    /// `status` in the open list, after the options and the empty message, so a screen reader
    /// says it when it changes. Vercel's kit places it anywhere in the list. With it the
    /// announcer says no count, so the descriptor the app's poll builds needs it too.
    pub fn status_message(mut self, render: impl Fn(&S) -> El + 'static) -> Self {
        self.wiring.messages.status = Some(Rc::new(render));
        self
    }

    /// The list's empty message, vercel's `ComboboxEmpty`, such as "No movies match". It reads
    /// as a polite `status` in the open list while the list holds no option, so a screen
    /// reader says it as it appears. With it the announcer says no "No results", so the
    /// descriptor the app's poll builds needs it too.
    pub fn empty_message(mut self, render: impl Fn(&S) -> El + 'static) -> Self {
        self.wiring.messages.empty = Some(Rc::new(render));
        self
    }

    /// The combobox, to place in the page or in a popup's content: what `layout` makes of the
    /// parts, the field with the combobox's role, name and state. `label` is the app's
    /// visible label. While open, the list goes into `layer`.
    pub fn view(
        &self,
        s: &S,
        cx: &Cx<S>,
        label: El,
        layer: &mut Layer<S>,
        layout: impl FnOnce(ComboboxParts) -> El,
    ) -> El {
        let wiring = &self.wiring;
        let keys = wiring.keys;
        let within = layer.within();
        let level_key = layer.field_handler();
        let popup = layer
            .overlays(s)
            .popup(keys.id(), Machine::<C::Key>::policy());
        let (rows, state) = (wiring.lens.read)(s);
        let view = Rc::new(state.machine.presentation(rows, &popup));
        let page = match self.rows {
            Mount::All => PAGE,
            Mount::Virtual(height) => {
                let viewport = cx.layout_size(&keys.popup()).map(|[_, h]| h);
                height.page_stride(viewport)
            }
        };
        let (open, disabled) = (view.is_open(), state.machine.disabled());
        // Typing filters the list, and with inline completion also completes the text.
        let completes = match state.machine.completes_inline() {
            true => AutoComplete::Both,
            false => AutoComplete::List,
        };
        let named_by = keys.part("label");
        layer.site(keys.owner(), false);

        let lens = wiring.lens;
        let (on_change, on_key, on_assistive) = (wiring.clone(), wiring.clone(), wiring.clone());
        let id = keys.id();
        let field = (self.field)(s, text_input(&state.editor, self.style).single_line())
            .key(keys.owner())
            .data(TheField(id))
            .role("combobox")
            .labelled_by(named_by.clone())
            .expanded(open)
            .has_popup(HasPopup::Listbox)
            .controls(keys.popup())
            .auto_complete(completes)
            .disabled(disabled)
            .on_edit(move |s: &mut S| (lens.split)(s).1.editor_as_rune_reaches_it())
            .on_input_change(move |s: &mut S, tx: &mut Tx| on_change.record_unseen_edit(s, tx))
            .on_input_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                on_key.field_key(s, ev, tx, within, page, &level_key)
            })
            // A pointer's press on the text goes to the editor and runs no handler, so only
            // assistive technology's Expand, Collapse and Click come here.
            .on_press_tx(move |s: &mut S, tx: &mut Tx| {
                on_assistive.run(s, tx, within, Input::Action(Action::Toggle));
            })
            // The observer sees that press, before the editor places the caret, and Rune's hit
            // test says whether it goes to the field, not to something drawn over it. The poll
            // opens the list if it left focus in the field.
            .on_any_press(move |_: &mut S, button, p: PointerEvent, tx: &mut Tx| {
                if button != PointerButton::Primary || disabled {
                    return;
                }
                crate::layer::hit_test(tx, &p, move |s: &mut S, hit, _| {
                    let on_field = hit.and_then(|hit| hit.data::<TheField>());
                    if on_field.is_some_and(|field| field.0 == id) {
                        (lens.split)(s).1.pressed_on_field = true;
                    }
                });
            });
        let field = crate::layer::polls_when_focus_moves(field);
        let descendant = view.highlighted().map(|index| match self.rows {
            Mount::All => keys.row(view.key(index)),
            Mount::Virtual(_) => keys.pinned_option(view.key(index)),
        });
        let field = match descendant {
            Some(key) => field.active_descendant(key),
            None => field,
        };
        // A press on one of these leaves the field focused, with its text selection, so the
        // list stays open through the press, in a dialog too.
        let pressed = |part: El, press: fn(&Wiring<S, C>, &mut S, &mut Tx, Within)| {
            let part = part.keeps_text_selection();
            if disabled {
                return part;
            }
            let wiring = wiring.clone();
            part.on_press_tx(move |s: &mut S, tx: &mut Tx| press(&wiring, s, tx, within))
        };
        let toggle: fn(&Wiring<S, C>, &mut S, &mut Tx, Within) = |wiring, s, tx, within| {
            wiring.run(s, tx, within, Input::Action(Action::Toggle));
        };
        let trigger = (self.trigger)(s, open)
            .key(keys.part("trigger"))
            .a11y_hidden();
        let clear = (self.clear.1)(s)
            .key(keys.part("clear"))
            .role("button")
            .label(self.clear.0.clone());
        if open {
            // A press on neither the box nor the list closes it, even one that moves no focus.
            let list = self.list(s, &view, &named_by, within);
            let list = crate::layer::press_zone(list, id, within);
            layer.overlay(crate::layer::sees_presses(list, wiring.window, id));
        }
        let parts = ComboboxParts {
            label: pressed(label.key(named_by.clone()), Wiring::press_that_only_opens),
            field,
            trigger: pressed(trigger, toggle),
            clear: pressed(clear, |wiring, s, tx, within| {
                wiring.run(s, tx, within, Input::Action(Action::Clear));
            }),
        };
        // The field is the combobox. The box only takes a pointer's press on its padding, and
        // leaves the accessibility tree, its children staying, rather than read as a button.
        let frame = layout(parts).key(keys.part("box")).role("presentation");
        crate::layer::press_zone(pressed(frame, Wiring::press_that_only_opens), id, within)
    }

    /// Call from the app's one `poll` (Rune allows one), every frame, through
    /// [`Window::poll_with`] so it runs right after the window's. It acts on text typed since
    /// the last frame, which opens and filters the list, and settles a close this widget
    /// never saw. It runs whether or not the combobox is in the view: a dialog that closed
    /// around it still has its text to put back. Returns whether state changed.
    pub fn poll(&self, s: &mut S, _now: f64, tx: &mut Tx) -> bool {
        let wiring = &self.wiring;
        let within = wiring.level_the_field_was_last_laid_out_in(s);
        (wiring.window.write)(s).polled(wiring.keys.id());
        // A press within the field's bounds that left focus on it was a press on the text.
        let pressed = std::mem::take(&mut (wiring.lens.split)(s).1.pressed_on_field);
        let is_open = |s: &S| (wiring.window.read)(s).is_open(wiring.keys.id());
        let opened = pressed && tx.focused() == Some(wiring.keys.owner()) && !is_open(s) && {
            wiring.press_that_only_opens(s, tx, within);
            is_open(s)
        };
        let seen = wiring.act_on_unseen_edit(s, tx, within);
        let synchronized = seen.acted_on_one || {
            let field = wiring.field_now(s, tx);
            let told = wiring.hand_to_machine(s, tx, within, &seen, Input::Synchronize(field));
            told.changed
        };
        wiring.say_what_the_announcer_owes(s, tx);
        opened || synchronized
    }

    /// For a Rune handler of the app's: open, close, choose, clear, disable. An open nests
    /// under the level the field was last laid out in.
    pub fn dispatch(&self, s: &mut S, action: Action<C::Key>, tx: &mut Tx) {
        let within = self.wiring.level_the_field_was_last_laid_out_in(s);
        self.wiring.run(s, tx, within, Input::Action(action));
    }

    /// Sets the value from the app and writes the field. `on_change` is not called. A key no
    /// option holds, and text when the combobox takes its value from the list only, are refused
    /// and nothing changes. What the user was typing is dropped.
    pub fn set_value(
        &self,
        s: &mut S,
        value: Value<C::Key>,
        tx: &mut Tx,
    ) -> Result<(), InvalidValue<C::Key>> {
        let wiring = &self.wiring;
        let query_before = wiring.query_before(s);
        let popup = (wiring.window.read)(s).popup(wiring.keys.id(), Machine::<C::Key>::policy());
        let (rows, state) = (wiring.lens.split)(s);
        let out = state.machine.set_value(rows, &popup, value)?;
        state.unseen_edit = None;
        wiring.deliver(s, tx, out, query_before);
        Ok(())
    }

    /// Its `focus_group` exists only so Rune reports unselected options as unselected:
    /// nothing in it takes focus, so core's group navigation never runs.
    fn list(&self, s: &S, view: &Rc<Presentation<C::Key>>, named_by: &str, within: Within) -> El {
        let keys = self.wiring.keys;
        let len = view.len();
        let option = option_builder(
            self.wiring.clone(),
            self.render.clone(),
            view.clone(),
            within,
            matches!(self.rows, Mount::Virtual(_)),
        );
        let Placement { side, align, gap } = self.placement;
        let surface = (self.surface)(s)
            .key(keys.popup())
            .role("listbox")
            .labelled_by(named_by.to_owned())
            .focus_group()
            .preserve_focus_on_press(true)
            .instant_changes()
            // A press no option takes (a disabled one, the padding) stops here: with no
            // handler it would reach the page under the list.
            .on_press(|_: &mut S| {})
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .anchored_fit(keys.part("box"), side, align, gap);
        let surface = match self.rows {
            Mount::All => {
                let (rows, _) = (self.wiring.lens.read)(s);
                let built = (0..len).map(|index| {
                    let label = rows.label(view.source_index(index));
                    let (kind, key) = (view.row_kind(index), view.key(index));
                    Mounted::of(kind, key, &label, option(s, index))
                });
                let listed = row::in_groups(keys, || (self.group)(s), built.collect::<Vec<_>>());
                surface.children(listed)
            }
            Mount::Virtual(height) => {
                surface.child(virtual_rows_with_a_pinned_copy_of_the_highlight(
                    s,
                    keys,
                    view,
                    height.points(),
                    option,
                ))
            }
        };
        let no_option = (0..len).all(|index| view.row_kind(index) != RowKind::Choice);
        let surface = surface
            .busy(self.wiring.loading(s))
            .children(self.wiring.messages.in_the_list(s, keys, no_option));
        match self.transition {
            Some(transition) => surface.transition(transition),
            None => surface,
        }
    }
}

fn virtual_rows_with_a_pinned_copy_of_the_highlight<S: 'static, K>(
    s: &S,
    keys: Keys,
    view: &Rc<Presentation<K>>,
    height: f32,
    option: impl Fn(&S, usize) -> El + 'static,
) -> El
where
    K: Clone + Eq + Hash + Debug + Display + 'static,
{
    let highlighted = view.highlighted();
    let pinned_copy = highlighted.map(|index| {
        option(s, index)
            .key(keys.pinned_option(view.key(index)))
            .h(height)
            .w_full()
            .absolute(0.0, index as f32 * height)
    });
    let keyed = view.clone();
    let blank_where_highlighted = col()
        .key(keys.stack())
        .w_full()
        .growth(GrowthSpec::default())
        .virtual_rows(
            view.len(),
            height,
            move |_: &S, index| Cow::Owned(keys.row(keyed.key(index))),
            move |s: &S, index| match highlighted == Some(index) {
                true => el().w_full().h(height).a11y_hidden(),
                false => option(s, index).h(height),
            },
        );
    col()
        .w_full()
        .child(blank_where_highlighted)
        .children(pinned_copy)
}

fn option_builder<S: 'static, C>(
    wiring: Wiring<S, C>,
    render: Render<S, C::Key>,
    view: Rc<Presentation<C::Key>>,
    within: Within,
    headings: bool,
) -> impl Fn(&S, usize) -> El + 'static
where
    C: Collection + ?Sized + 'static,
    C::Key: Display + 'static,
{
    let places = Places::of(view.len(), |index| view.row_kind(index));
    move |s: &S, index: usize| {
        let (rows, _) = (wiring.lens.read)(s);
        let key = view.key(index);
        let row = RowView {
            index,
            key,
            label: rows.label(view.source_index(index)),
            kind: view.row_kind(index),
            selected: view.selected() == Some(index),
            active: view.highlighted() == Some(index),
            disabled: view.disabled(index),
            matched: view.matched(index),
        };
        let visuals = render(s, &row);
        let option = match row.kind {
            RowKind::Choice => row::option(visuals, wiring.keys, &row, &places),
            RowKind::GroupHeader if headings => row::heading(visuals, wiring.keys, &row),
            RowKind::GroupHeader | RowKind::Separator => row::hidden(visuals, wiring.keys, &row),
        };
        let option = option.focusable(false);
        if row.kind != RowKind::Choice || row.disabled {
            return option;
        }
        let (on_move, on_press) = (wiring.clone(), wiring.clone());
        let (moved_over, pressed) = (key.clone(), key.clone());
        option
            .on_pointer_move_local(move |s: &mut S, _, tx: &mut Tx| {
                let told = on_move.run(s, tx, within, Input::Hover(moved_over.clone()));
                if !told.changed {
                    tx.live_only();
                }
            })
            .on_press_tx(move |s: &mut S, tx: &mut Tx| {
                let choose = Action::Choose(pressed.clone());
                on_press.run(s, tx, within, Input::Action(choose));
            })
    }
}

impl<S: 'static, C> Wiring<S, C>
where
    C: Collection + ?Sized,
    C::Key: Display,
{
    fn spot(&self, within: Within) -> Spot<S> {
        Spot {
            window: self.window,
            id: self.keys.id(),
            policy: Machine::<C::Key>::policy(),
            within,
        }
    }

    fn level_the_field_was_last_laid_out_in(&self, s: &S) -> Within {
        (self.window.read)(s)
            .site(self.keys.owner())
            .map_or(Within::PAGE, |site| site.within)
    }

    fn field_now(&self, s: &S, tx: &Tx) -> Field {
        let editor = &(self.lens.read)(s).1.editor;
        let (start, end) = editor.range();
        Field {
            active: tx.focused() == Some(self.keys.owner())
                && (self.window.read)(s).window_focused(),
            caret: (start == end).then_some(end),
            composing: editor.is_composing(),
        }
    }

    fn record_unseen_edit(&self, s: &mut S, tx: &mut Tx) {
        let id = self.keys.id();
        let now = (self.window.read)(s)
            .popup(id, Machine::<C::Key>::policy())
            .session();
        let (_, state) = (self.lens.split)(s);
        let before = &state.before_next_change;
        let (from, to) = before.selected;
        let kind = EditKind::classify(&before.text, from..to, &state.editor.text);
        let session = state.unseen_edit.map_or(now, |unseen| unseen.session);
        state.unseen_edit = Some(UnseenEdit { session, kind });
        state.field_is_now_before_the_next_change();
        (self.window.write)(s).owes_poll(id, tx.clock());
        tx.wake_at(tx.clock());
    }

    fn field_key(
        &self,
        s: &mut S,
        ev: &KeyEvent,
        tx: &mut Tx,
        within: Within,
        page: NonZeroUsize,
        level_key: &OnKey<S>,
    ) -> bool {
        let seen = self.act_on_unseen_edit(s, tx, within);
        let composing = (self.lens.read)(s).1.editor.is_composing();
        if ev.key == Key::Escape && !composing {
            let overlays = (self.window.read)(s);
            let tooltip = overlays
                .tooltip()
                .and_then(|trigger| overlays.site(trigger));
            let tooltip_at_this_level = tooltip.is_some_and(|site| site.within == within);
            if !overlays.is_open(self.keys.id()) || tooltip_at_this_level {
                return level_key(s, ev, tx);
            }
        }
        let Some(press) = keys::press(ev, tx) else {
            return false;
        };
        let input = Input::Key {
            press,
            composing,
            page,
        };
        self.hand_to_machine(s, tx, within, &seen, input).handled
    }

    fn press_that_only_opens(&self, s: &mut S, tx: &mut Tx, within: Within) {
        let seen = self.act_on_unseen_edit(s, tx, within);
        if !(self.window.read)(s).is_open(self.keys.id()) {
            self.hand_to_machine(s, tx, within, &seen, Input::Action(Action::Toggle));
        }
    }

    fn run(&self, s: &mut S, tx: &mut Tx, within: Within, input: Input<'_, C::Key>) -> Told {
        let seen = self.act_on_unseen_edit(s, tx, within);
        self.hand_to_machine(s, tx, within, &seen, input)
    }

    fn act_on_unseen_edit(&self, s: &mut S, tx: &mut Tx, within: Within) -> EditsSeen {
        let state = (self.lens.split)(s).1;
        let Some(UnseenEdit { session, kind }) = state.unseen_edit.take() else {
            return EditsSeen {
                acted_on_one: false,
            };
        };
        let text = state.editor.text.clone();
        let edit = ObservedEdit {
            session,
            text,
            kind,
        };
        self.transact(s, tx, within, Input::Edited(edit));
        let field = self.field_now(s, tx);
        self.transact(s, tx, within, Input::Synchronize(field));
        EditsSeen { acted_on_one: true }
    }

    fn hand_to_machine(
        &self,
        s: &mut S,
        tx: &mut Tx,
        within: Within,
        _: &EditsSeen,
        input: Input<'_, C::Key>,
    ) -> Told {
        self.transact(s, tx, within, input)
    }

    /// The filter text before an input, while the app hears it change or a status reader asks
    /// the announcer to say the results of typed text, whoever filters the rows.
    fn query_before(&self, s: &S) -> Option<String> {
        let heard = self.query_change.is_some() || self.status.is_some();
        let query = (self.lens.read)(s).1.machine.filter_query();
        heard.then(|| query.to_owned())
    }

    fn transact(&self, s: &mut S, tx: &mut Tx, within: Within, input: Input<'_, C::Key>) -> Told {
        let query_before = self.query_before(s);
        let out = popup::transact(s, tx.clock(), self.spot(within), |s, popup| {
            let (rows, state) = (self.lens.split)(s);
            state.machine.apply(rows, popup, input)
        });
        (self.window.write)(s).settled_by_poll(self.keys.id());
        self.deliver(s, tx, out, query_before)
    }

    fn deliver(
        &self,
        s: &mut S,
        tx: &mut Tx,
        out: Outcome<C::Key>,
        query_before: Option<String>,
    ) -> Told {
        let keys = self.keys;
        if let Some(write) = out.editor {
            (self.lens.split)(s).1.write(write);
        }
        for effect in out.effects {
            match effect {
                Effect::Focus { visible, .. } if tx.focused() != Some(keys.owner()) => {
                    tx.focus(keys.owner(), visible)
                }
                Effect::Reveal {
                    target: ListTarget::Item(key),
                } => tx.scroll_into_view_in(keys.popup(), keys.row(&key)),
                Effect::Announce(Announcement::ResultCount(count)) if self.status.is_none() => {
                    self.say_count(tx, count.get())
                }
                Effect::Announce(Announcement::NoResults) if self.status.is_none() => {
                    self.say_count(tx, 0)
                }
                _ => {}
            }
        }
        let query = (self.lens.read)(s).1.machine.filter_query();
        if let Some(before) = query_before
            && query != before
        {
            let query = query.to_owned();
            if let Some(query_change) = &self.query_change {
                query_change(s, &query, tx);
            }
            if self.status.is_some() {
                (self.lens.split)(s).1.announcer_owes = Owed::ResultsForTypedText;
            }
        }
        if out.value == ValueChange::User
            && let Some(change) = &self.change
        {
            let value = (self.lens.read)(s).1.machine.value().to_value();
            change(s, value, tx);
        }
        Told {
            handled: out.handled,
            changed: out.changed,
        }
    }

    fn say_count(&self, tx: &mut Tx, count: usize) {
        if self.messages.status.is_some() {
            return;
        }
        let words = match count {
            0 if self.messages.empty.is_some() => return,
            0 => "No results".to_owned(),
            1 => "1 result".to_owned(),
            count => format!("{count} results"),
        };
        tx.announce(words, LiveRegion::Polite)
    }

    fn loading(&self, s: &S) -> bool {
        let status = self.status.as_ref();
        status.is_some_and(|status| status(s) == Status::Loading)
    }

    fn say_results(&self, s: &mut S, tx: &mut Tx) {
        if self.messages.status.is_some() || !self.open_on_typed_text(s) {
            return;
        }
        if self.loading(s) {
            (self.lens.split)(s).1.announcer_owes = Owed::CountOnceLoadingSaidLands;
            return tx.announce("Loading", LiveRegion::Polite);
        }
        let popup = (self.window.read)(s).popup(self.keys.id(), Machine::<C::Key>::policy());
        let (rows, state) = (self.lens.read)(s);
        let view = state.machine.presentation(rows, &popup);
        let options = (0..view.len()).filter(|&index| view.row_kind(index) == RowKind::Choice);
        let count = options.count();
        self.say_count(tx, count);
    }

    fn say_what_the_announcer_owes(&self, s: &mut S, tx: &mut Tx) {
        let loading = self.loading(s);
        let owes = &mut (self.lens.split)(s).1.announcer_owes;
        match *owes {
            Owed::ResultsForTypedText => {}
            Owed::CountOnceLoadingSaidLands if !loading => {}
            _ => return,
        }
        *owes = Owed::Nothing;
        self.say_results(s, tx);
    }

    fn open_on_typed_text(&self, s: &S) -> bool {
        let query = (self.lens.read)(s).1.machine.filter_query();
        !javascript_trim(query).is_empty() && (self.window.read)(s).is_open(self.keys.id())
    }
}
