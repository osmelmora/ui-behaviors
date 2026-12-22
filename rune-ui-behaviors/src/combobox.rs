use std::borrow::Cow;
use std::fmt::{Debug, Display};
use std::hash::Hash;
use std::num::NonZeroUsize;
use std::rc::Rc;

use rune::{
    AutoComplete, Cx, El, GrowthSpec, HasPopup, Key, KeyEvent, LiveRegion, Orientation, Pick,
    Picked, PointerButton, PointerEvent, ScrollSpec, TextEdit, TextStyle, Transition, Tx, col, el,
    row, text, text_input,
};
use ui_behaviors::async_options::{Status, javascript_trim};
use ui_behaviors::combobox::{
    Action, EditKind, EditorWrite, Field, Input, InvalidValue, ObservedEdit, Outcome, Presentation,
    Value, ValueChange, ValueRef,
};
use ui_behaviors::overlay::{PopupId, Within};
use ui_behaviors::popup::{Popup, Session};
use ui_behaviors::{
    Announcement, Collection, Combobox as Machine, Coverage, Effect, LayoutDirection, ListTarget,
    RowKind,
};

use crate::keys::{self, Keys};
use crate::layer::{Layer, OnKey, Window};
use crate::lens::Lens;
use crate::messages::{Messages, ReadStatus};
use crate::popup::{self, Placement, Spot};
use crate::row::{self, Mounted, Places, Render, RowView};
use crate::r#virtual::RowHeight;

const PAGE: NonZeroUsize = NonZeroUsize::new(10).unwrap();

type OnChange<S, K> = Rc<dyn Fn(&mut S, Value<K>, &mut Tx)>;
type OnValuesChange<S, K> = Rc<dyn Fn(&mut S, Vec<K>, &mut Tx)>;
type OnQueryChange<S> = Rc<dyn Fn(&mut S, &str, &mut Tx)>;
type Decorate<S> = Rc<dyn Fn(&S, El) -> El>;
type RenderTrigger<S> = Rc<dyn Fn(&S, bool) -> El>;
type RenderPart<S> = Rc<dyn Fn(&S) -> El>;
type RenderChip<S, K> = Rc<dyn Fn(&S, &ChipView<'_, K>) -> El>;
type NameRemove = Rc<dyn Fn(&str) -> String>;
type SetResult<K> = Result<Outcome<K>, InvalidValue<K>>;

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
    /// Where the last press went down, in window points, for the one move Rune's release of a
    /// still press reports there ([`ComboboxState::is_the_release_of_a_still_press`]). Rune
    /// shows a widget no release and no move outside its elements, but the window's root sees
    /// every move, and the first with no button held is the release
    /// ([`Layer::on_button_up`](crate::layer::Layer::on_button_up)). A button held still brings
    /// none, whatever keys come meanwhile. The poll after the frame of that move ends it, as do
    /// a move over an option and a poll that finds the list closed.
    pressed_at: Option<Press>,
    /// A value the app set while an input method composed shows its text once the composition
    /// ends with no text: Rune's `replace_text` would cancel the composition.
    value_text_waits: bool,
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
struct Press {
    at: [f32; 2],
    button_came_up: bool,
}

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
            pressed_at: None,
            value_text_waits: false,
            announcer_owes: Owed::Nothing,
        }
    }

    /// The committed value, not the text being typed. In a free-text combobox
    /// ([`ui_behaviors::Combobox::free_text`]) every edit commits, so it is the text the
    /// combobox last heard. [`ValueRef::Empty`] in a multiple combobox, whose values
    /// [`ComboboxState::values`] reads.
    pub fn value(&self) -> ValueRef<'_, K> {
        self.machine.value()
    }

    /// The committed values in the order chosen, as [`ui_behaviors::Combobox::values`]: a
    /// multiple combobox's, or a single one's option key.
    pub fn values(&self) -> impl Iterator<Item = &K> {
        self.machine.values()
    }

    /// The text that filters the list: what was typed since the list last closed, a choice,
    /// or a clear, else empty. In a free-text combobox it is else the value's text, so a
    /// reopened list lists what the text matches. An app that filters its own rows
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
        self.value_text_waits = false;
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

    /// Rune reports the release of a press as a move to where it is, with no button held,
    /// though a still pointer made none.
    fn is_the_release_of_a_still_press(&self, p: &PointerEvent) -> bool {
        !p.pressing
            && self
                .pressed_at
                .is_some_and(|press| press.at == [p.window_x, p.window_y])
    }

    fn button_came_up(&mut self) {
        if let Some(press) = &mut self.pressed_at {
            press.button_came_up = true;
        }
    }

    fn poll_ends_the_press_after_its_release(&mut self) {
        self.pressed_at = self.pressed_at.filter(|press| !press.button_came_up);
    }

    fn show_the_value_text_once_composed(&mut self) -> bool {
        let shows = self.value_text_waits && !self.editor.is_composing();
        if shows {
            let text = self.machine.query().to_owned();
            self.write(EditorWrite::Committed(text));
        }
        shows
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
    /// A multiple combobox's values as chips, in the order chosen, in a horizontal `toolbar`
    /// the label names, as vercel's `ComboboxChips`. It reads nothing while it holds no chip.
    /// `None` in a single combobox.
    pub chips: Option<El>,
}

/// One chip as the kit draws it: a value of a multiple combobox.
#[non_exhaustive]
pub struct ChipView<'a, K> {
    /// The value's key.
    pub key: &'a K,
    /// The value's label ([`ui_behaviors::Combobox::labels`]), or the key's `Display` text
    /// while no label is known, as vercel falls back to the value. The adapter already names
    /// the chip with it.
    pub label: &'a str,
    /// The combobox is disabled: the chip takes no focus and its remove button no press.
    pub disabled: bool,
}

/// An editable combobox over the rows `C` in the app's root state `S`, its state a
/// [`ComboboxState`] the app stores. A cheap descriptor: build it where needed, in `view`
/// and in the app's `poll`.
///
/// The view is a box around a text field, and the field is the `combobox`: it is named by
/// the label, says whether it is expanded, and controls the list. While open, a non-modal
/// `listbox` anchored to the box goes into the [`Layer`]. Focus never goes to the list: the
/// highlighted option is the field's `active_descendant`, options take no focus, and a press on
/// one keeps the field focused. Typing filters and opens the list. Down and Up open it on the first and
/// last option, Alt+Down on none. While it is open the arrows wrap, PageUp and PageDown stop
/// at the ends, Enter commits, Escape and Alt+Up close, and Tab closes and moves on. Home,
/// End and Space stay the field's. While it is closed Enter is the field's and Escape goes
/// to the field's level, as [`Layer::field`] sends it, so it closes a dialog the combobox
/// sits in. Do not pass the field through [`Layer::field`] yourself.
///
/// Enter with nothing highlighted commits the option the field's text spells, a shown
/// completion included, and nothing when nothing was typed. Every close that is no commit
/// puts the text back to the value's, or, with `allow_custom_value`, makes the text the
/// value: the text as shown, except that Escape drops a completion. A free-text combobox
/// does neither, as [Autocomplete](#autocomplete) says. A press on neither the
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
/// # Autocomplete
///
/// A state made with [`ui_behaviors::Combobox::free_text`] is vercel's autocomplete: a search
/// box that suggests, whose text is the value, as the
/// [machine's docs](ui_behaviors::combobox#free-text) say. Nothing else is wired: the view and
/// [`Combobox::poll`] read the mode from the state.
///
/// [`Combobox::on_change`] hears every edit: [`Value::Custom`] with the text as typed, spaces
/// and all, or [`Value::Empty`], and a suggestion chosen by Enter or a press as
/// [`Value::Option`]. The field shows a key at once. The combobox hears the edit at the next
/// [`Combobox::poll`] or the next key in the field, whichever comes first, so `on_change` runs
/// up to a frame after the key. That is the only path to the text: the adapter adds no other
/// callback for it.
///
/// Enter with a suggestion highlighted fills it in, closes the list and submits nothing. Enter
/// with nothing highlighted, the list open or closed, closes the list, keeps the text and leaves
/// the key to the field: Rune runs the field's `on_submit`, or with none presses the window's
/// default button. `on_submit` stays the app's, set on the input [`Combobox::field`] hands the
/// kit. Typing reaches the combobox before the key that follows it, so typing and Enter in one
/// frame submit all that was typed. No close puts the text back or trims it: Escape drops a
/// shown completion and keeps what was typed, and every other close keeps the completion too.
/// A list reopened on the text lists what it matches, and the suggestion chosen reads
/// `selected` in it. [`Combobox::set_value`] replaces the text.
///
/// Differences from vercel's autocomplete at `21c25165`, besides the
/// [machine's](ui_behaviors::combobox#free-text):
///
/// - `on_change` runs up to a frame after the key. Vercel's `onValueChange` runs in the input
///   event.
/// - A chosen suggestion is [`Value::Option`]. For vercel's `submitOnSelect`, the app submits
///   from `on_change` when it hears that variant: the Enter that chose is the combobox's, and
///   Rune runs no `on_submit` for it. This submits only when the value changes: choosing the
///   suggestion the value already holds is no change, so `on_change` doesn't run and nothing is
///   submitted. Vercel's `submitOnSelect` submits on every choice.
///
/// # Multiple values
///
/// A state made with [`ui_behaviors::Combobox::multiple`] holds any number of values, as the
/// [machine's docs](ui_behaviors::combobox#multiple-values) say. Its list says
/// `multiselectable`, and every option holding a value reads `selected`. A choice toggles an
/// option and leaves the list open, and [`Combobox::on_values_change`] hears every value. It
/// leaves the highlight where it was, and only a pointer that moves highlights, as vercel's
/// does: after a press where the pointer rested, Enter toggles the option highlighted before.
///
/// [`ComboboxParts::chips`] shows each value as a chip: a `group` named by the value's label,
/// around the kit's visuals ([`Combobox::chip`]) and a remove button ([`Combobox::chip_remove_button`]).
/// Neither a chip nor its remove button is a Tab stop. A press on the toolbar's empty space
/// focuses the field as the pointer goes down and leaves the list as it was, and the toolbar
/// names no action for assistive technology, as vercel's does. The arrow toward the chips
/// (Left, or Right in a [right to left](Layer::rtl) window), with the caret at the start of the
/// field and no text selected, focuses the last chip. On a chip the arrows move between chips and
/// past the last one back to the field, Escape goes back to the field, and Backspace and Delete
/// remove its value and focus the chip before it, else the chip after it, else the field.
/// Backspace in the empty field removes the last value. A press on a remove button removes its
/// value and leaves focus in the field. Each removal is announced as "Pear removed", vercel's
/// default words. Focus on a chip keeps the list open. Enter on a chip does nothing, and presses
/// no default button, as a browser submits no form for Enter outside a text field. A chip that
/// leaves the view while focused, as when the app sets the values, gives focus back to the field.
///
/// With [`ui_behaviors::Combobox::max_values`] reached, every option holding no value reads
/// disabled, and the arrows and the pointer still reach it. The app's select-all control
/// dispatches [`Action::ToggleAll`] and reads [`Combobox::coverage`].
///
/// Differences from vercel's chips at `35162ea`:
///
/// - Vercel's chips toolbar holds the input too. Here the field is a part of its own that the kit
///   places, and the toolbar holds the chips only.
/// - The toolbar reads nothing while it holds no chip. Vercel's always reads, the input in it.
/// - A focused chip that leaves the view gives focus to the field. Vercel leaves that to the
///   browser, which drops focus to the page, and Rune would move it to the next Tab stop. The
///   field keeps the user in the combobox.
/// - The words for a removal are fixed, as the count's are. Vercel's `announcement` lets the
///   app word them.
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
    chips: Chips<S, C::Key>,
    rows: Mount,
    placement: Placement,
    transition: Option<Transition>,
}

struct Chips<S, K> {
    row: RenderPart<S>,
    chip: RenderChip<S, K>,
    remove_name: NameRemove,
    remove: RenderPart<S>,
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
    values_change: Option<OnValuesChange<S, C::Key>>,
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
            values_change: self.values_change.clone(),
            query_change: self.query_change.clone(),
            status: self.status.clone(),
            messages: self.messages.clone(),
        }
    }
}

/// What `on_change` or `on_values_change` hears of one input.
enum Heard<K> {
    Value(Value<K>),
    Values(Vec<K>),
}

struct Told {
    handled: bool,
    changed: bool,
}

#[derive(Clone, Copy)]
struct PageAndDirection {
    page: NonZeroUsize,
    direction: LayoutDirection,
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
                values_change: None,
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
            chips: Chips {
                row: Rc::new(|_| row().gap(4.0)),
                chip: Rc::new(|_, chip| row().gap(2.0).child(text(chip.label.to_owned()))),
                remove_name: Rc::new(|label| format!("Remove {label}")),
                remove: Rc::new(|_| text("×")),
            },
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

    /// The kit's row around a multiple combobox's chips ([`ComboboxParts::chips`]). The adapter
    /// adds its key, role, name and chips. Default: a row with a gap of 4 points.
    pub fn chips(mut self, render: impl Fn(&S) -> El + 'static) -> Self {
        self.chips.row = Rc::new(render);
        self
    }

    /// The kit's box for one chip. The adapter keys it, makes it a `group` named by the
    /// value's label, wires its keys and puts the remove button in it as its last child.
    /// Default: the label as text, in a row with a gap of 2 points.
    pub fn chip(mut self, render: impl Fn(&S, &ChipView<'_, C::Key>) -> El + 'static) -> Self {
        self.chips.chip = Rc::new(render);
        self
    }

    /// The kit's visuals for a chip's remove button, and the name assistive technology reads
    /// for it, made from the value's label. Default: "×", named "Remove Pear" for Pear, as
    /// vercel's examples name it. The adapter keeps the button from taking focus whatever the
    /// visuals set, as vercel's `tabindex=-1` keeps it out of the Tab order, and a press or
    /// assistive technology's Click still presses it.
    pub fn chip_remove_button(
        mut self,
        name: impl Fn(&str) -> String + 'static,
        render: impl Fn(&S) -> El + 'static,
    ) -> Self {
        self.chips.remove_name = Rc::new(name);
        self.chips.remove = Rc::new(render);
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
    /// or typed text kept as the value. In a free-text combobox every edit is a change, heard
    /// up to a frame after its key, as [Autocomplete](Combobox#autocomplete) says. Not called
    /// for the value [`Combobox::set_value`] sets, nor in a multiple combobox, which calls
    /// [`Combobox::on_values_change`].
    pub fn on_change(mut self, change: impl Fn(&mut S, Value<C::Key>, &mut Tx) + 'static) -> Self {
        self.wiring.change = Some(Rc::new(change));
        self
    }

    /// Called in a multiple combobox with every value, in order, after the user changes them:
    /// a toggle, a removal, a clear or [`Action::ToggleAll`]. Not called for
    /// [`Combobox::set_values`].
    pub fn on_values_change(
        mut self,
        change: impl Fn(&mut S, Vec<C::Key>, &mut Tx) + 'static,
    ) -> Self {
        self.wiring.values_change = Some(Rc::new(change));
        self
    }

    /// Called with [`ComboboxState::filter_query`] whenever it changes, before the rows are
    /// read again: an app that filters its own rows
    /// ([`Filter::Off`](ui_behaviors::combobox::Filter::Off)) refilters here, and the list, the
    /// highlight and the announced count follow the rows it leaves. Empty text asks for every
    /// row. It runs before [`Combobox::on_change`] for the same edit, which still hears the
    /// user's value when this sets another.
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
        let direction = layer.direction();

        let lens = wiring.lens;
        layer.on_button_up(Rc::new(move |s: &mut S| {
            (lens.split)(s).1.button_came_up();
        }));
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
            .on_input_key(keys::shows_ring(
                move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                    let laid = PageAndDirection { page, direction };
                    on_key.field_key(s, ev, tx, within, laid, &level_key)
                },
            ))
            // A pointer's press on the text goes to the editor and runs no handler, so only
            // assistive technology's Expand, Collapse and Click come here.
            .on_press(move |s: &mut S, tx: &mut Tx| {
                on_assistive.run(s, tx, within, Input::Action(Action::Toggle));
            })
            // The observer sees that press, before the editor places the caret, and Rune's hit
            // test says whether it goes to the field, not to something drawn over it. The poll
            // opens the list if it left focus in the field.
            .on_any_press(move |s: &mut S, button, p: PointerEvent, tx: &mut Tx| {
                (lens.split)(s).1.pressed_at = Some(Press {
                    at: [p.window_x, p.window_y],
                    button_came_up: false,
                });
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
            part.on_press(move |s: &mut S, tx: &mut Tx| press(&wiring, s, tx, within))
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
        let chips = (state.machine.is_multiple())
            .then(|| self.chip_row(s, &named_by, within, direction, disabled));
        let parts = ComboboxParts {
            label: pressed(label.key(named_by.clone()), Wiring::press_that_only_opens),
            field,
            trigger: pressed(trigger, toggle),
            clear: pressed(clear, |wiring, s, tx, within| {
                wiring.run(s, tx, within, Input::Action(Action::Clear));
            }),
            chips,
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
        let composed = (wiring.lens.split)(s).1.show_the_value_text_once_composed();
        let state = (wiring.lens.split)(s).1;
        // Rune runs no handler for a composition that ends with no text, so input that may end
        // one asks for the next frame, whose poll writes the value's text.
        if state.value_text_waits && tx.input_waiting() {
            tx.wake_at(tx.clock());
        }
        state.poll_ends_the_press_after_its_release();
        // A press within the field's bounds that left focus on it was a press on the text.
        let pressed = std::mem::take(&mut state.pressed_on_field);
        let is_open = |s: &S| (wiring.window.read)(s).is_open(wiring.keys.id());
        if !is_open(s) {
            (wiring.lens.split)(s).1.pressed_at = None;
        }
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
        composed || opened || synchronized
    }

    /// For a Rune handler of the app's: open, close, choose, clear, disable, and in a multiple
    /// combobox remove a value or toggle every listed option. An open nests under the level
    /// the field was last laid out in.
    pub fn dispatch(&self, s: &mut S, action: Action<C::Key>, tx: &mut Tx) {
        let within = self.wiring.level_the_field_was_last_laid_out_in(s);
        self.wiring.run(s, tx, within, Input::Action(action));
    }

    /// Whether a multiple combobox's select-all control reads checked, mixed or unchecked: how
    /// many of the enabled options listed now hold a value
    /// ([`ui_behaviors::Combobox::coverage`]). `None` in a single combobox. O(rows).
    pub fn coverage(&self, s: &S) -> Option<Coverage> {
        let wiring = &self.wiring;
        let popup = (wiring.window.read)(s).popup(wiring.keys.id(), Machine::<C::Key>::policy());
        let (rows, state) = (wiring.lens.read)(s);
        state.machine.coverage(rows, &popup)
    }

    /// Sets a multiple combobox's values from the app, in this order, as
    /// [`ui_behaviors::Combobox::set_values`] does. The text and a close the combobox never saw
    /// follow the rules of [`Combobox::set_value`]: what the user is typing stays, composed text
    /// too, and the close is settled first. `on_values_change` never hears the values set. A
    /// single combobox takes the first key, as [`Combobox::set_value`] does, and `on_change`
    /// hears that close's commit.
    pub fn set_values(
        &self,
        s: &mut S,
        values: impl IntoIterator<Item = C::Key>,
        tx: &mut Tx,
    ) -> Result<(), InvalidValue<C::Key>> {
        self.set_with(s, tx, |machine, rows, popup| {
            machine.set_values(rows, popup, values)
        })
    }

    fn set_with(
        &self,
        s: &mut S,
        tx: &mut Tx,
        set: impl FnOnce(&mut Machine<C::Key>, &C, &Popup) -> SetResult<C::Key>,
    ) -> Result<(), InvalidValue<C::Key>> {
        let wiring = &self.wiring;
        let within = wiring.level_the_field_was_last_laid_out_in(s);
        let _: EditsSeen = wiring.act_on_unseen_edit(s, tx, within);
        let popup =
            |s: &S| (wiring.window.read)(s).popup(wiring.keys.id(), Machine::<C::Key>::policy());
        let (query_before, ended) = (wiring.query_before(s), popup(s));
        let settled = (wiring.lens.split)(s).1.machine.settle(&ended);
        wiring.deliver(s, tx, settled, query_before);
        let query_before = wiring.query_before(s);
        let popup = popup(s);
        let (rows, state) = (wiring.lens.split)(s);
        let mut out = set(&mut state.machine, rows, &popup)?;
        if state.editor.is_composing() && out.editor.take().is_some() {
            state.value_text_waits = true;
        }
        wiring.deliver(s, tx, out, query_before);
        Ok(())
    }

    fn chip_row(
        &self,
        s: &S,
        named_by: &str,
        within: Within,
        direction: LayoutDirection,
        disabled: bool,
    ) -> El {
        let keys = self.wiring.keys;
        let (rows, state) = (self.wiring.lens.read)(s);
        let chips: Vec<El> = (state.machine.labels(rows).into_iter())
            .map(|(key, label)| {
                let label = label.map_or_else(|| key.to_string(), Cow::into_owned);
                let view = ChipView {
                    key,
                    label: &label,
                    disabled,
                };
                let remove = (self.chips.remove)(s)
                    .key(keys.chip_remove(key))
                    .role("button")
                    .label((self.chips.remove_name)(&label))
                    .disabled(disabled)
                    .focusable(false)
                    .keeps_text_selection();
                let chip = (self.chips.chip)(s, &view)
                    .key(keys.chip(key))
                    .role("group")
                    .label(label.clone())
                    .disabled(disabled);
                if disabled {
                    return chip.child(remove);
                }
                let (on_key, on_remove) = (self.wiring.clone(), self.wiring.clone());
                let (keyed, removed) = (key.clone(), key.clone());
                let remove = remove.on_press(move |s: &mut S, tx: &mut Tx| {
                    let remove = Action::Remove(removed.clone());
                    on_remove.run(s, tx, within, Input::Action(remove));
                });
                chip.focusable(true)
                    .tab_index(-1)
                    .focus_return(keys.owner())
                    .on_key(keys::shows_ring(
                        move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                            on_key.chip_key(s, ev, tx, within, Some(keyed.clone()), direction)
                        },
                    ))
                    .child(remove)
            })
            .collect();
        let toolbar = (self.chips.row)(s)
            .key(keys.part("chips"))
            .role("toolbar")
            .labelled_by(named_by.to_owned())
            .orientation(Orientation::Horizontal);
        let toolbar = match chips.is_empty() {
            true => toolbar.a11y_hidden(),
            false => toolbar.children(chips),
        };
        let toolbar = match disabled {
            true => toolbar,
            // Vercel's toolbar focuses the input on pointer down, its `preventDefault` leaving
            // focus where it was until then, and exposes no action. A double press handler
            // makes the toolbar a press's target with no action for assistive technology, so
            // the box's press, which opens the list, never runs for a press on the gap.
            false => toolbar
                .preserve_focus_on_press(true)
                .on_double_press(|_: &mut S| {})
                .on_any_press(move |_: &mut S, button, p: PointerEvent, tx: &mut Tx| {
                    if button != PointerButton::Primary {
                        return;
                    }
                    let gap = keys.part("chips");
                    let pick = Pick::new().interactive(true);
                    let on_gap = move |_: &mut S, hit: Option<Picked>, tx: &mut Tx| {
                        let on_gap = hit.is_some_and(|hit| hit.key() == Some(gap.as_str()));
                        if on_gap && tx.focused() != Some(keys.owner()) {
                            tx.focus(keys.owner(), false);
                        }
                    };
                    tx.element_at_with(p.window_x, p.window_y, pick, on_gap);
                }),
        };
        crate::layer::polls_when_focus_moves(toolbar)
    }

    /// Sets the value from the app, as [`ui_behaviors::Combobox::set_value`] does, and writes
    /// the field. A key no option holds, and text when the combobox takes its value from the
    /// list only, are refused and the value stays as the user left it. A multiple combobox
    /// takes any key, as [`Combobox::set_values`] does, and refuses text.
    ///
    /// A close the popup made since the last input, one the combobox never saw, is settled
    /// first, as [`Combobox::poll`] would settle it. `on_change` hears that close's commit, the
    /// user's change, as vercel's `onValueChange` does, and never hears the value set.
    ///
    /// The text follows vercel's controlled `value`: what the user is typing stays in the field
    /// and keeps filtering the list, text typed in the same frame too, which is read first. Text
    /// an input method is composing is typed text too: once the composition ends, the field
    /// holds what it committed, and the new value's text only when it committed none. A field
    /// holding no user edit shows the new value's text.
    ///
    /// A free-text combobox's text is its value, so the value set replaces the text, what the
    /// user typed too, as [`ui_behaviors::Combobox::set_value`] says. Text typed in the same
    /// frame is heard by `on_change` first, and a composition still wins as above. An app may
    /// set the value from inside `on_change`.
    pub fn set_value(
        &self,
        s: &mut S,
        value: Value<C::Key>,
        tx: &mut Tx,
    ) -> Result<(), InvalidValue<C::Key>> {
        self.set_with(s, tx, |machine, rows, popup| {
            machine.set_value(rows, popup, value)
        })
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
            .multiselectable((self.wiring.lens.read)(s).1.machine.is_multiple())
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

pub(crate) fn virtual_rows_with_a_pinned_copy_of_the_highlight<S: 'static, K>(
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
        )
        .virtual_overscan(row::OVERSCAN, row::OVERSCAN_EDGE);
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
        let kind = view.row_kind(index);
        let reads_disabled = view.disabled(index) || view.blocked(index);
        let takes_the_pointer = kind == RowKind::Choice && !view.disabled(index);
        let row = RowView {
            index,
            key,
            label: rows.label(view.source_index(index)),
            kind,
            selected: view.is_selected(index),
            active: view.highlighted() == Some(index),
            disabled: reads_disabled,
            matched: view.matched(index),
        };
        let visuals = render(s, &row);
        let option = match row.kind {
            RowKind::Choice => row::option(visuals, wiring.keys, &row, &places),
            RowKind::GroupHeader if headings => row::heading(visuals, wiring.keys, &row),
            RowKind::GroupHeader | RowKind::Separator => row::hidden(visuals, wiring.keys, &row),
        };
        let option = option.focusable(false);
        if !takes_the_pointer {
            return option;
        }
        let (on_move, on_press) = (wiring.clone(), wiring.clone());
        let (moved_over, pressed) = (key.clone(), key.clone());
        option
            .on_pointer_move_local(move |s: &mut S, p: PointerEvent, tx: &mut Tx| {
                // Vercel's highlight follows the pointer's moves only, so a press's release
                // where it went down leaves the highlight to the next Enter.
                let state = (on_move.lens.split)(s).1;
                let release = state.is_the_release_of_a_still_press(&p);
                state.pressed_at = None;
                if release {
                    tx.live_only();
                    return;
                }
                let told = on_move.run(s, tx, within, Input::Hover(moved_over.clone()));
                if !told.changed {
                    tx.live_only();
                }
            })
            .on_press(move |s: &mut S, tx: &mut Tx| {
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
        let chip = self.keys.chip(&"");
        let focused = tx.focused();
        let on_field = focused == Some(self.keys.owner());
        let on_chip = focused.is_some_and(|key| key.starts_with(&chip));
        Field {
            active: (on_field || on_chip) && (self.window.read)(s).window_focused(),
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
        state.value_text_waits = false;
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
        PageAndDirection { page, direction }: PageAndDirection,
        level_key: &OnKey<S>,
    ) -> bool {
        let seen = self.act_on_unseen_edit(s, tx, within);
        let state = (self.lens.read)(s).1;
        let composing = state.editor.is_composing();
        let at_start = state.editor.range() == (0, 0) && !composing;
        if at_start
            && state.machine.is_multiple()
            && matches!(ev.key, Key::Left | Key::Right)
            && let Some(press) = keys::press(ev, tx)
        {
            let input = Input::ChipKey {
                chip: None,
                press,
                direction,
            };
            if self.hand_to_machine(s, tx, within, &seen, input).handled {
                return true;
            }
        }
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

    /// Enter on a chip is taken whatever the machine does with it, so it presses no default
    /// button: a browser submits no form for Enter outside a text field.
    fn chip_key(
        &self,
        s: &mut S,
        ev: &KeyEvent,
        tx: &mut Tx,
        within: Within,
        chip: Option<C::Key>,
        direction: LayoutDirection,
    ) -> bool {
        let seen = self.act_on_unseen_edit(s, tx, within);
        let Some(press) = keys::press(ev, tx) else {
            return false;
        };
        let input = Input::ChipKey {
            chip,
            press,
            direction,
        };
        self.hand_to_machine(s, tx, within, &seen, input).handled || ev.key == Key::Enter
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
        // The user's change, read before `on_query_change` may set another value, which the
        // app is told of no change for.
        let heard = (out.value == ValueChange::User).then(|| {
            let machine = &(self.lens.read)(s).1.machine;
            match machine.is_multiple() {
                true => Heard::Values(machine.values().cloned().collect()),
                false => Heard::Value(machine.value().to_value()),
            }
        });
        for effect in out.effects {
            match effect {
                Effect::Focus {
                    target: ListTarget::Owner,
                    visible,
                } if tx.focused() != Some(keys.owner()) => tx.focus(keys.owner(), visible),
                Effect::Focus {
                    target: ListTarget::Item(key),
                    visible,
                } => tx.focus(keys.chip(&key), visible),
                Effect::Removed {
                    target: ListTarget::Item(key),
                    label,
                } => {
                    let label = label.unwrap_or_else(|| key.to_string());
                    tx.announce(format!("{label} removed"), LiveRegion::Polite)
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
        match heard {
            Some(Heard::Values(values)) => {
                if let Some(change) = &self.values_change {
                    change(s, values, tx);
                }
            }
            Some(Heard::Value(value)) => {
                if let Some(change) = &self.change {
                    change(s, value, tx);
                }
            }
            None => {}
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
