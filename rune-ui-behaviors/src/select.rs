use std::borrow::Cow;
use std::fmt::Display;
use std::num::NonZeroUsize;
use std::rc::Rc;

use rune::{Color, Cx, El, HasPopup, KeyEvent, Transition, Tx};
use ui_behaviors::async_options::Status;
use ui_behaviors::overlay::Within;
use ui_behaviors::popup::{Opener, Popup};
use ui_behaviors::select::{Input, Outcome, ValueChange, format_labels};
use ui_behaviors::{Collection, ListTarget, RowKind, Select as State};

use crate::keys::{self, Keys};
use crate::layer::{Layer, Window};
use crate::lens::Lens;
use crate::messages::{Messages, ReadStatus};
use crate::popup::{self, Chrome, Placement, ReturnTo, Spot, TriggerView};
use crate::row::{self, Mounted, Places, Render, RowView};
use crate::tooltip::{self, Tooltip};

const PAGE: NonZeroUsize = NonZeroUsize::new(10).unwrap();

type OnChange<S, K> = Rc<dyn Fn(&mut S, K, &mut Tx)>;
type OnValuesChange<S, K> = Rc<dyn Fn(&mut S, Vec<K>, &mut Tx)>;

/// A select-only combobox over the rows `C` in the app's root state `S`, its state a
/// [`ui_behaviors::Select`] the app stores. A cheap descriptor: build it where needed.
///
/// The trigger is a `combobox`: one Tab stop, named `name`, the value's label as its value.
/// While open, the list is a modal `listbox` named by the trigger, anchored to it and mounted
/// through the [`Layer`], with every option mounted and real focus on the highlighted one.
/// The pure machine owns every key: on the trigger Enter, Space, the arrows, Home, End and
/// Alt+Down open and typing selects without opening; in the list the arrows, Home, End, paging
/// and typeahead move, Enter, Space and Alt+Up choose, Escape cancels and Tab closes and moves
/// on. A press outside closes and reaches nothing.
///
/// While the list is open Rune's tree holds only the list, so the trigger and its `expanded`
/// state are not exposed until it closes.
///
/// A group header's options sit in a `group` it names, and a separator is never read, as the
/// [crate docs](crate#group-headers-and-separators) say. The trigger shows the value's own
/// label, never its group's, as vercel's does.
///
/// A state made with [`ui_behaviors::Select::multiple`] holds any number of values. The list
/// then says `multiselectable` and every option that holds a value reads `selected`. A press,
/// Enter or Space toggles an option and the list stays open with focus on it, and Alt+Up closes
/// it. The trigger's value is every value's label in the order chosen, joined with ", " or as
/// [`Select::max_labels`] says, and a value no row holds shows the label its row last had. See
/// [`ui_behaviors::select`] for the rules and how they differ from vercel's.
pub struct Select<S, C: Collection + ?Sized> {
    wiring: Wiring<S, C>,
    chrome: Chrome<S>,
    render: Render<S, C::Key>,
    group: row::Group<S>,
    messages: Messages<S>,
    status: Option<ReadStatus<S>>,
    max_labels: Option<usize>,
}

struct Wiring<S, C: Collection + ?Sized> {
    keys: Keys,
    window: Window<S>,
    lens: Lens<S, C, State<C::Key>>,
    change: Option<OnChange<S, C::Key>>,
    values_change: Option<OnValuesChange<S, C::Key>>,
}

impl<S, C: Collection + ?Sized> Clone for Wiring<S, C> {
    fn clone(&self) -> Self {
        Wiring {
            keys: self.keys,
            window: self.window,
            lens: self.lens,
            change: self.change.clone(),
            values_change: self.values_change.clone(),
        }
    }
}

impl<S: 'static, C> Select<S, C>
where
    C: Collection + ?Sized + 'static,
    C::Key: Display + 'static,
{
    /// `scope` keys the trigger and prefixes the list's and options' keys, and names the select
    /// in `window`'s overlays; unique in the window.
    pub fn new(scope: &'static str, window: Window<S>, lens: Lens<S, C, State<C::Key>>) -> Self {
        Select {
            wiring: Wiring {
                keys: Keys::new(scope),
                window,
                lens,
                change: None,
                values_change: None,
            },
            chrome: Chrome::default(),
            render: row::label_only(),
            group: row::full_width(),
            messages: Messages::default(),
            status: None,
            max_labels: None,
        }
    }

    /// The kit's trigger. Default: the value's label as text, else the name.
    pub fn trigger(mut self, render: impl Fn(&S, &TriggerView<'_>) -> El + 'static) -> Self {
        self.chrome.trigger = Rc::new(render);
        self
    }

    /// The kit's popup box (fill, shadow, padding, width, scrolling); the options go inside
    /// it. Default: a plain column.
    ///
    /// Give it some area of its own, padding or a minimum height. Rune can't focus an element
    /// with no area, so a list with no options and no area gets no keys: Escape and a press
    /// outside still close it, but Tab stays trapped.
    ///
    /// A gap on the box spaces its options and groups. It doesn't reach the options inside a
    /// group, which take the gap of [`Select::group`].
    pub fn surface(mut self, render: impl Fn(&S) -> El + 'static) -> Self {
        self.chrome.surface = Rc::new(render);
        self
    }

    /// The kit's visuals for one option. Default: the label as text.
    pub fn row(mut self, render: impl Fn(&S, &RowView<'_, C::Key>) -> El + 'static) -> Self {
        self.render = Rc::new(render);
        self
    }

    /// The kit's box around one group's header and options. Default: a column as wide as the
    /// list. The adapter adds the group's key, role, name and options, so the kit sets none of
    /// those.
    ///
    /// A gap set on the [`surface`](Select::surface) doesn't reach the options inside a group,
    /// as a CSS flex gap doesn't reach inside a nested element. A kit that spaces its options
    /// with a gap sets the same gap here.
    pub fn group(mut self, render: impl Fn(&S) -> El + 'static) -> Self {
        self.group = Rc::new(render);
        self
    }

    /// Where the list sits against the trigger. Default: below it, start-aligned, 4 points away.
    pub fn placement(mut self, placement: Placement) -> Self {
        self.chrome.placement = placement;
        self
    }

    /// The list's motion. Rune's default fades it in and takes over ten frames to leave;
    /// tests pass `Transition::none()` so it mounts and unmounts within the frame.
    pub fn transition(mut self, transition: Transition) -> Self {
        self.chrome.transition = Some(transition);
        self
    }

    /// The fill Rune paints on the option that has focus (`El::focus_highlight`), from the
    /// keyboard or the pointer. Default: the view's focus color.
    pub fn highlight(mut self, color: Color) -> Self {
        self.chrome.highlight = Some(color);
        self
    }

    /// A tooltip for the trigger.
    pub fn tooltip(mut self, tooltip: Tooltip<S>) -> Self {
        self.chrome.tooltip = Some(tooltip);
        self
    }

    /// Whether the options the app loads are loading or failed, vercel's `status`. An app that
    /// loads them with [`AsyncOptions`](ui_behaviors::async_options::AsyncOptions) reads its
    /// [`status`](ui_behaviors::async_options::AsyncOptions::status) here. The list reads busy
    /// while they load, as vercel's `aria-busy` does.
    pub fn status(mut self, status: impl Fn(&S) -> Status + 'static) -> Self {
        self.status = Some(Rc::new(status));
        self
    }

    /// The list's status message, vercel's `SelectStatus`: the app's words for options it
    /// loads, such as "Loading…", "Couldn't load countries" or "24 shown". It reads as a polite
    /// `status` in the open list, after the options and the empty message, so a screen reader
    /// says it when it changes. Vercel's kit places it anywhere in the list.
    pub fn status_message(mut self, render: impl Fn(&S) -> El + 'static) -> Self {
        self.messages.status = Some(Rc::new(render));
        self
    }

    /// The list's empty message, vercel's `SelectEmpty`, such as "No countries". It reads as a
    /// polite `status` in the open list while the list holds no option, so a screen reader
    /// says it as it appears.
    pub fn empty_message(mut self, render: impl Fn(&S) -> El + 'static) -> Self {
        self.messages.empty = Some(Rc::new(render));
        self
    }

    /// Called with the new value after the user changes it: a choice in the list, or typing on
    /// the closed trigger. Not called for [`Input::SetValue`], nor in a multiple select, which
    /// calls [`Select::on_values_change`].
    pub fn on_change(mut self, change: impl Fn(&mut S, C::Key, &mut Tx) + 'static) -> Self {
        self.wiring.change = Some(Rc::new(change));
        self
    }

    /// Called in a multiple select with every value, in order, after the user changes them: a
    /// toggle in the list or [`Input::ToggleAll`]. Not called for [`Input::SetValues`].
    pub fn on_values_change(
        mut self,
        change: impl Fn(&mut S, Vec<C::Key>, &mut Tx) + 'static,
    ) -> Self {
        self.wiring.values_change = Some(Rc::new(change));
        self
    }

    /// How many labels a multiple select's trigger shows before it counts the rest, as in
    /// "Latte, Mocha, and 2 more", vercel's `maxLabels`. Default: every label, joined with ", ".
    pub fn max_labels(mut self, max: usize) -> Self {
        self.max_labels = Some(max);
        self
    }

    /// The trigger element, to place in the page; while open, the list goes into `layer`.
    /// `cx` pins `S` to the view's root state.
    pub fn view(&self, s: &S, cx: &Cx<S>, name: &str, layer: &mut Layer<S>) -> El {
        let (rows, select) = (self.wiring.lens.read)(s);
        let keys = self.wiring.keys;
        let within = layer.within();
        let popup = layer
            .overlays(s)
            .popup(keys.id(), State::<C::Key>::policy());
        let view = TriggerView {
            name,
            value: self.shown_value(rows, select),
            open: popup.is_open(),
            disabled: select.disabled(),
        };
        let trigger = self
            .chrome
            .trigger(s, keys, "combobox", &view, HasPopup::Listbox);
        let trigger = match &view.value {
            Some(value) => trigger.a11y_value(value.to_string()),
            None => trigger,
        };
        let tooltip = self.chrome.tooltip.as_ref();
        let trigger = tooltip::place_trigger(trigger, s, layer, keys, tooltip);
        if view.open {
            layer.push_leaf_modal(self.list(s, cx, &popup, within));
        }
        if view.disabled {
            return trigger;
        }
        let (on_key, on_press) = (self.wiring.clone(), self.wiring.clone());
        trigger
            .on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                let Some(press) = keys::press(ev, tx) else {
                    return false;
                };
                on_key.run(s, tx, within, |rows, select, popup| {
                    select.on_trigger_key(rows, popup, &press)
                })
            })
            .on_press(move |s: &mut S, tx: &mut Tx| {
                tooltip::hide_and_hold_hover_off(on_press.window, on_press.keys.owner(), s, tx);
                on_press.apply(s, within, Input::Open(Opener::Press), tx)
            })
    }

    /// For a Rune handler of the app's: open, close, set the value, disable, or a select-all
    /// control's [`Input::ToggleAll`]. Carries out the focus the transition asks for, and calls
    /// `on_change` or `on_values_change` only for a user's change. An open nests under the level
    /// the trigger was last laid out in.
    pub fn dispatch(&self, s: &mut S, input: Input<C::Key>, tx: &mut Tx) {
        let keys = self.wiring.keys;
        let within = (self.wiring.window.read)(s)
            .site(keys.owner())
            .map_or(Within::PAGE, |site| site.within);
        self.wiring.apply(s, within, input, tx)
    }

    fn shown_value<'a>(&self, rows: &'a C, select: &'a State<C::Key>) -> Option<Cow<'a, str>> {
        if !select.is_multiple() {
            return select.value_index(rows).map(|i| rows.label(i));
        }
        let labels: Vec<Cow<'_, str>> = (select.labels(rows).into_iter())
            .map(|(key, label)| label.unwrap_or_else(|| Cow::Owned(key.to_string())))
            .collect();
        (!labels.is_empty()).then(|| Cow::Owned(format_labels(&labels, self.max_labels)))
    }

    fn list(&self, s: &S, cx: &Cx<S>, popup: &Popup, within: Within) -> El {
        let wiring = &self.wiring;
        let keys = wiring.keys;
        let (rows, select) = (wiring.lens.read)(s);
        let highlight = self.chrome.highlight.unwrap_or_else(|| cx.focus_color());
        let (active, len) = (select.active(rows, popup), rows.len());
        let row_of = popup::row_of_element(rows, keys);
        let places = Places::of(len, |i| rows.row_kind(i));
        let built = (0..len).map(|i| {
            let key = rows.key(i);
            let view = RowView {
                index: i,
                key: &key,
                label: rows.label(i),
                kind: rows.row_kind(i),
                selected: select.is_value(rows, i),
                active: active == Some(i),
                disabled: rows.disabled(i),
                matched: &[],
            };
            let visuals = (self.render)(s, &view);
            let row = match view.kind {
                RowKind::Choice => row::option(visuals, keys, &view, &places),
                RowKind::GroupHeader | RowKind::Separator => row::hidden(visuals, keys, &view),
            };
            let row = match (view.kind, view.disabled) {
                (RowKind::Choice, false) => {
                    let (wiring, chosen) = (wiring.clone(), key.clone());
                    row.focusable(true)
                        .focus_return(keys.row(&key))
                        .focus_highlight(highlight)
                        .on_press(move |s: &mut S, tx: &mut Tx| {
                            wiring.apply(s, within, Input::Choose(chosen.clone()), tx)
                        })
                }
                (RowKind::Choice, true) => row.focusable(false).focus_highlight(highlight),
                _ => row.focusable(false),
            };
            Mounted::of(view.kind, &key, &view.label, row)
        });
        let listed = row::in_groups(keys, || (self.group)(s), built.collect::<Vec<_>>());
        let no_option = (0..len).all(|i| rows.row_kind(i) != RowKind::Choice);
        let messages = self.messages.in_the_list(s, keys, no_option);
        let loading = self
            .status
            .as_ref()
            .is_some_and(|status| status(s) == Status::Loading);
        let (on_key, on_dismiss) = (wiring.clone(), wiring.clone());
        let surface = self
            .chrome
            .surface(s, keys, "listbox")
            .busy(loading)
            .multiselectable(select.is_multiple())
            .children(listed)
            .children(messages)
            .on_key(keys::shows_ring(
                move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                    let Some(press) = keys::press(ev, tx) else {
                        return false;
                    };
                    let focused = tx
                        .focused()
                        .and_then(|element| row_of.get(element))
                        .cloned();
                    on_key.run(s, tx, within, |rows, select, popup| {
                        if let Some(focused) = &focused {
                            select.observe_focus(rows, popup, focused);
                        }
                        select.on_popup_key(rows, popup, &press, PAGE)
                    })
                },
            ));
        popup::modal(
            surface,
            wiring.spot(within),
            move |s: &mut S, reason, tx: &mut Tx| {
                on_dismiss.apply(s, within, Input::Close(reason), tx)
            },
        )
    }
}

impl<S: 'static, C> Wiring<S, C>
where
    C: Collection + ?Sized,
    C::Key: Display,
{
    fn apply(&self, s: &mut S, within: Within, input: Input<C::Key>, tx: &mut Tx) {
        self.run(s, tx, within, |rows, select, popup| {
            select.apply(rows, popup, input)
        });
    }

    fn spot(&self, within: Within) -> Spot<S> {
        Spot {
            window: self.window,
            id: self.keys.id(),
            policy: State::<C::Key>::policy(),
            within,
        }
    }

    fn run<F>(&self, s: &mut S, tx: &mut Tx, within: Within, drive: F) -> bool
    where
        F: FnOnce(&C, &mut State<C::Key>, &mut Popup) -> Outcome<C::Key>,
    {
        let out = popup::transact(s, tx.clock(), self.spot(within), |s, popup| {
            let (rows, select) = (self.lens.split)(s);
            drive(rows, select, popup)
        });
        self.deliver(s, tx, out)
    }

    fn deliver(&self, s: &mut S, tx: &mut Tx, out: Outcome<C::Key>) -> bool {
        popup::carry_effects(tx, self.keys, out.effects, |target| match target {
            ListTarget::Item(key) => Some(self.keys.row(key)),
            ListTarget::Owner => None,
        });
        let to = ReturnTo::Trigger(self.keys.owner());
        popup::carry_return(tx, to, State::<C::Key>::policy(), out.popup);
        if out.value != ValueChange::User {
            return out.handled;
        }
        let select = (self.lens.read)(s).1;
        if select.is_multiple() {
            if let Some(change) = &self.values_change {
                let values = select.values().cloned().collect();
                change(s, values, tx);
            }
        } else if let Some(change) = &self.change
            && let Some(value) = select.value().cloned()
        {
            change(s, value, tx);
        }
        out.handled
    }
}
