use std::rc::Rc;

use rune::{Cx, El, KeyEvent, TextEdit, TextStyle, Transition, Tx, col, row, text, text_input};
use ui_behaviors::DatePicker as Model;
use ui_behaviors::calendar::{DayView, Days, Refused, Value};
use ui_behaviors::date::{Date, FieldOrder, Weekday, format_numeric, parse_numeric};
use ui_behaviors::date_picker::{InputKey, Outcome};
use ui_behaviors::popup::{CloseReason, Input, Opener, OpeningKey};

use crate::calendar::{self, Calendar, CalendarParts, CalendarWords, StepButtonView};
use crate::keys::{self, Keys};
use crate::layer::{Layer, Window};
use crate::lens::Lens;
use crate::popover::Popover;
use crate::popup::{Placement, TriggerView};

/// A date picker's state for the app to store: the [`ui_behaviors::DatePicker`] and its fields'
/// editors. Change it through [`DatePicker`], which reads the app's words and dates, so the model
/// is read-only from here.
pub struct DatePickerState {
    model: Model,
    editors: [TextEdit; 2],
}

impl DatePickerState {
    /// Wraps `model`. The fields show its dates from the first frame.
    pub fn new(model: Model) -> Self {
        DatePickerState {
            model,
            editors: [TextEdit::default(), TextEdit::default()],
        }
    }

    /// The model, read-only: change it with [`DatePicker::set_value`] and the calls beside it.
    pub fn model(&self) -> &Model {
        &self.model
    }
}

/// The words a date picker reads, each from the app's root state `S`. The defaults are English,
/// as in vercel-labs/ui. The calendar's own words are [`DatePicker::calendar_words`].
pub struct DatePickerWords<S> {
    /// The field's name in single mode: "Date".
    pub field: fn(&S) -> String,
    /// The start field's name in range mode: "Start date".
    pub start: fn(&S) -> String,
    /// The end field's name in range mode: "End date".
    pub end: fn(&S) -> String,
    /// The popup's name, given whether it picks a range: "Choose date", "Choose dates".
    pub dialog: fn(&S, bool) -> String,
    /// The trigger's name, from the popup's name and the value's dates in
    /// [`CalendarWords::date`]'s words, none, one or a range's two: "Choose date, Friday,
    /// October 16, 2026", "Choose dates, … to …".
    pub trigger: fn(&S, &str, &[String]) -> String,
    /// The Clear button's name: "Clear".
    pub clear: fn(&S) -> String,
}

impl<S> Clone for DatePickerWords<S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S> Copy for DatePickerWords<S> {}

impl<S> Default for DatePickerWords<S> {
    fn default() -> Self {
        DatePickerWords {
            field: |_| "Date".to_owned(),
            start: |_| "Start date".to_owned(),
            end: |_| "End date".to_owned(),
            dialog: |_, range| if range { "Choose dates" } else { "Choose date" }.to_owned(),
            trigger: |_, dialog, dates| match dates {
                [] => dialog.to_owned(),
                [date] => format!("{dialog}, {date}"),
                [start, end, ..] => format!("{dialog}, {start} to {end}"),
            },
            clear: |_| "Clear".to_owned(),
        }
    }
}

/// A preset, for the kit's renderer. The kit returns its look; the adapter adds key, role,
/// name, pressed and disabled states and the press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PresetView<'a> {
    /// The preset's name.
    pub label: &'a str,
    /// The value is the preset's.
    pub pressed: bool,
    /// The preset's value can't be picked.
    pub disabled: bool,
}

/// A date picker's parts on the page, each already keyed, named and wired, for the kit to lay
/// out.
#[non_exhaustive]
pub struct DatePickerParts {
    /// The field, or in range mode the start's field.
    pub input: El,
    /// The end's field, in range mode.
    pub end_input: Option<El>,
    /// The button that opens and closes the popup, named by its value.
    pub trigger: El,
    /// The button that empties the value.
    pub clear: El,
    /// The format to type, which describes the fields, as in "YYYY-MM-DD".
    pub hint: El,
}

/// The popup's parts, for [`DatePicker::popup`] to lay out.
#[non_exhaustive]
pub struct DatePickerPopup {
    /// The calendar's heading, Previous, Next and grids.
    pub calendar: CalendarParts,
    /// The presets, in the order [`DatePicker::presets`] gives them.
    pub presets: Vec<El>,
}

type Format<S> = Rc<dyn Fn(&S, Date) -> String>;
type Parse<S> = Rc<dyn Fn(&S, &str) -> Option<Date>>;
type Hint<S> = Rc<dyn Fn(&S) -> String>;
type Today<S> = Rc<dyn Fn(&S) -> Option<Date>>;
type Unavailable<S> = Rc<dyn Fn(&S, Date) -> bool>;
type OnChange<S> = Rc<dyn Fn(&mut S, &Value, &mut Tx)>;
type Presets<S> = Rc<dyn Fn(&S) -> Vec<(String, Value)>>;
type PresetRender<S> = Rc<dyn Fn(&S, &PresetView<'_>) -> El>;
type Layout<S> = Rc<dyn Fn(&S, DatePickerPopup) -> El>;
type Decorate<S> = Rc<dyn Fn(&S, El) -> El>;
type Look<S> = Rc<dyn Fn(&S) -> El>;
type RenderTrigger<S> = Rc<dyn for<'a> Fn(&S, &TriggerView<'a>) -> El>;

/// A date picker over the app's [`DatePickerState`] in its root state `S`: one text field, or
/// two for a range's ends, where a user types a date, and a trigger that opens a [`Calendar`]
/// in a [`Popover`]. A cheap descriptor: build it where needed, in `view` and in a handler that
/// sets the value. See [`ui_behaviors::date_picker`] for the behavior it binds.
///
/// **The fields.** Each is a text field named by [`DatePickerWords`], described by the hint, and
/// read invalid while its committed text isn't a date that can be picked, or while the value's
/// own date for it can't be picked, as one the app sets can be. Typing changes only its text.
/// Enter or focus leaving it commits the text through [`DatePicker::parse`], and Enter goes on to
/// the app, as a form's default button hears it. Alt+Down opens the popup. The field sits inside
/// [`Layer::field`], so Escape works as in any field of its level. Its element key is
/// `scope/input`, and the end's `scope/end-input`. A field takes the text it shows as it gains
/// focus, and a value the picker changes reaches it at once. A format the app changes on its own,
/// as with [`DatePicker::numeric`] or [`DatePicker::format`], shows at once but a focused field
/// goes on editing the text it took: change the format while no field has focus.
///
/// **The trigger** is a button named by the value, as in "Choose date, Friday, October 16,
/// 2026", keyed `scope`. It opens a `dialog` named "Choose date", whose focus goes to the
/// calendar's Tab stop: the selected date, else today, else the first date that can be picked.
/// Opening commits text still typed, shows the selected date's month, and forgets the day
/// focused last. A pick that completes a value closes the popup and focus goes back to the
/// trigger, unless `close_on_select` is off. Escape drops a range's waiting start first, then
/// closes the popup back to the trigger. A disabled picker's trigger reads disabled and opens
/// nothing.
///
/// **Clear** empties the value and focuses the field, keyed `scope/clear`. **Presets** sit in the
/// popup, keyed `scope/preset/0` on: a preset reads pressed while the value is its own, and
/// disabled while it can't be picked. A press picks its value and closes the popup unless
/// `close_on_select` is off.
///
/// The calendar's keys are the scope's too, as in `scope/d/2026-10-16`. [`DatePicker::on_change`]
/// hears a value a user changed, by typing, a pick, a preset or Clear. The app's own calls, such
/// as [`DatePicker::set_value`], call nothing back.
///
/// **Where this differs from vercel-labs/ui**, beyond the model's differences in
/// [`ui_behaviors::date_picker`]: Escape in a field works as in any field of its level, so with
/// no popup to close it blurs the field, and the blur commits the text. vercel leaves Escape in
/// the field alone. Typed dates read as ISO 8601 unless the app picks a numeric order
/// ([`DatePicker::numeric`]) or its own reader; vercel reads the page's locale.
pub struct DatePicker<S> {
    wiring: Wiring<S>,
    calendar: Calendar<S>,
    style: TextStyle,
    field: Decorate<S>,
    trigger: RenderTrigger<S>,
    surface: Rc<dyn Fn(&S) -> El>,
    clear: Option<Look<S>>,
    preset: PresetRender<S>,
    presets: Option<Presets<S>>,
    layout: Layout<S>,
    placement: Placement,
    transition: Option<Transition>,
}

struct Wiring<S> {
    keys: Keys,
    window: Window<S>,
    lens: Lens<S, (), DatePickerState>,
    words: DatePickerWords<S>,
    date_words: fn(&S, Date) -> String,
    numeric: Option<(FieldOrder, char)>,
    format: Option<Format<S>>,
    parse: Option<Parse<S>>,
    hint: Option<Hint<S>>,
    today: Option<Today<S>>,
    unavailable: Option<Unavailable<S>>,
    change: Option<OnChange<S>>,
}

impl<S> Clone for Wiring<S> {
    fn clone(&self) -> Self {
        Wiring {
            keys: self.keys,
            window: self.window,
            lens: self.lens,
            words: self.words,
            date_words: self.date_words,
            numeric: self.numeric,
            format: self.format.clone(),
            parse: self.parse.clone(),
            hint: self.hint.clone(),
            today: self.today.clone(),
            unavailable: self.unavailable.clone(),
            change: self.change.clone(),
        }
    }
}

impl<S: 'static> DatePicker<S> {
    /// `scope` keys the trigger and prefixes the picker's keys and its calendar's; unique in
    /// the window.
    pub fn new(scope: &'static str, window: Window<S>, lens: Lens<S, (), DatePickerState>) -> Self {
        let read = calendar::reader(move |s| (lens.read)(s).1.model.calendar());
        let write = calendar::writer(move |s| (lens.split)(s).1.model.calendar_mut());
        let calendar = Calendar::over(scope, read, write).on_pick(move |s: &mut S, tx: &mut Tx| {
            if (lens.read)(s).1.model.close_on_select() {
                let close = Input::Close(CloseReason::Selection);
                Popover::new(scope, window).dispatch(s, close, tx);
                // The pick focused its day: focus goes back to the trigger past it.
                let ring = tx.by_keys();
                tx.focus(scope, ring);
            }
        });
        DatePicker {
            wiring: Wiring {
                keys: Keys::new(scope),
                window,
                lens,
                words: DatePickerWords::default(),
                date_words: CalendarWords::<S>::default().date,
                numeric: None,
                format: None,
                parse: None,
                hint: None,
                today: None,
                unavailable: None,
                change: None,
            },
            calendar,
            style: TextStyle::new(14.0, 400.0),
            field: Rc::new(|_, field| field),
            trigger: Rc::new(|_, t| text(t.name.to_owned())),
            surface: Rc::new(|_| col()),
            clear: None,
            preset: Rc::new(|_, preset| text(preset.label.to_owned())),
            presets: None,
            layout: Rc::new(|_, popup| {
                let DatePickerPopup { calendar, presets } = popup;
                col()
                    .child(
                        row()
                            .child(calendar.previous)
                            .child(calendar.heading)
                            .child(calendar.next),
                    )
                    .child(row().children(calendar.grids))
                    .child(row().children(presets))
            }),
            placement: Placement::default(),
            transition: None,
        }
    }

    /// The calendar's visuals for one day; see [`Calendar::day`].
    pub fn day(mut self, render: impl Fn(&S, &DayView) -> El + 'static) -> Self {
        self.calendar = self.calendar.day(render);
        self
    }

    /// The calendar's visuals for a weekday; see [`Calendar::weekday`].
    pub fn weekday(mut self, render: impl Fn(&S, Weekday) -> El + 'static) -> Self {
        self.calendar = self.calendar.weekday(render);
        self
    }

    /// The calendar's visuals for Previous and Next; see [`Calendar::button`].
    pub fn button(mut self, render: impl Fn(&S, &StepButtonView) -> El + 'static) -> Self {
        self.calendar = self.calendar.button(render);
        self
    }

    /// The calendar's box for a cell with no day; see [`Calendar::blank`].
    pub fn blank(mut self, render: impl Fn(&S) -> El + 'static) -> Self {
        self.calendar = self.calendar.blank(render);
        self
    }

    /// The calendar's words, whose [`CalendarWords::date`] also names the trigger's dates.
    pub fn calendar_words(mut self, words: CalendarWords<S>) -> Self {
        self.wiring.date_words = words.date;
        self.calendar = self.calendar.words(words);
        self
    }

    /// The picker's own words. Default: [`DatePickerWords::default`], in English.
    pub fn words(mut self, words: DatePickerWords<S>) -> Self {
        self.wiring.words = words;
        self
    }

    /// Today's date: the calendar's Tab stop when nothing is selected, and the year a typed
    /// date without one takes in [`DatePicker::numeric`]. Default: none.
    pub fn today(mut self, today: impl Fn(&S) -> Option<Date> + 'static) -> Self {
        let today: Today<S> = Rc::new(today);
        let shared = today.clone();
        self.calendar = self.calendar.today(move |s| shared(s));
        self.wiring.today = Some(today);
        self
    }

    /// Whether a date is unavailable: it can't be typed, picked or preset. Default: none is.
    pub fn unavailable(mut self, unavailable: impl Fn(&S, Date) -> bool + 'static) -> Self {
        let unavailable: Unavailable<S> = Rc::new(unavailable);
        let shared = unavailable.clone();
        self.calendar = self.calendar.unavailable(move |s, d| shared(s, d));
        self.wiring.unavailable = Some(unavailable);
        self
    }

    /// Reads and writes dates in numbers in `order`, separated by `sep`, as
    /// [`parse_numeric`] and [`format_numeric`] do: "03.12.2026" for [`FieldOrder::Dmy`] and
    /// `'.'`. A date typed without a year takes today's, else the year of the first month the
    /// calendar shows. Default: ISO 8601, "2026-12-03".
    pub fn numeric(mut self, order: FieldOrder, sep: char) -> Self {
        self.wiring.numeric = Some((order, sep));
        self
    }

    /// How a date shows in a field, in place of ISO 8601 or [`DatePicker::numeric`].
    pub fn format(mut self, format: impl Fn(&S, Date) -> String + 'static) -> Self {
        self.wiring.format = Some(Rc::new(format));
        self
    }

    /// How a field's text that isn't blank reads as a date, `None` when it doesn't, in place of
    /// ISO 8601 or [`DatePicker::numeric`]. Blank text always clears.
    pub fn parse(mut self, parse: impl Fn(&S, &str) -> Option<Date> + 'static) -> Self {
        self.wiring.parse = Some(Rc::new(parse));
        self
    }

    /// The format to type, which describes the fields. Default: the numeric order's, as in
    /// "DD.MM.YYYY", else "YYYY-MM-DD".
    pub fn hint(mut self, hint: impl Fn(&S) -> String + 'static) -> Self {
        self.wiring.hint = Some(Rc::new(hint));
        self
    }

    /// The presets in the popup, each a name and the value it picks. Default: none.
    pub fn presets(mut self, presets: impl Fn(&S) -> Vec<(String, Value)> + 'static) -> Self {
        self.presets = Some(Rc::new(presets));
        self
    }

    /// The kit's look for a preset. Default: its name as text.
    pub fn preset(mut self, render: impl Fn(&S, &PresetView<'_>) -> El + 'static) -> Self {
        self.preset = Rc::new(render);
        self
    }

    /// The kit's look for Clear. Default: its name in [`DatePickerWords::clear`] as text.
    pub fn clear(mut self, render: impl Fn(&S) -> El + 'static) -> Self {
        self.clear = Some(Rc::new(render));
        self
    }

    /// The kit's field, which sizes and paints the text input it is handed.
    pub fn field(mut self, decorate: impl Fn(&S, El) -> El + 'static) -> Self {
        self.field = Rc::new(decorate);
        self
    }

    /// The fields' text style. Default: 14 points, regular.
    pub fn text_style(mut self, style: TextStyle) -> Self {
        self.style = style;
        self
    }

    /// The kit's trigger; see [`Popover::trigger`]. Default: its name as text.
    pub fn trigger(mut self, render: impl Fn(&S, &TriggerView<'_>) -> El + 'static) -> Self {
        self.trigger = Rc::new(render);
        self
    }

    /// The kit's popup box; see [`Popover::surface`].
    pub fn surface(mut self, render: impl Fn(&S) -> El + 'static) -> Self {
        self.surface = Rc::new(render);
        self
    }

    /// Lays out the popup's content. Default: Previous, the heading and Next in a row, then the
    /// grids in a row, then the presets in a row.
    pub fn popup(mut self, layout: impl Fn(&S, DatePickerPopup) -> El + 'static) -> Self {
        self.layout = Rc::new(layout);
        self
    }

    /// Where the popup sits against the trigger; see [`Popover::placement`].
    pub fn placement(mut self, placement: Placement) -> Self {
        self.placement = placement;
        self
    }

    /// The popup's motion; see [`Popover::transition`].
    pub fn transition(mut self, transition: Transition) -> Self {
        self.transition = Some(transition);
        self
    }

    /// Called with the new value after a user changes it: a committed field, a pick in the
    /// calendar, a preset or Clear.
    pub fn on_change(mut self, change: impl Fn(&mut S, &Value, &mut Tx) + 'static) -> Self {
        let change: OnChange<S> = Rc::new(change);
        let shared = change.clone();
        self.calendar = self
            .calendar
            .on_change(move |s, value, tx| shared(s, value, tx));
        self.wiring.change = Some(change);
        self
    }

    /// The picker's parts on the page. While open, the popup goes into `layer`.
    pub fn view(&self, s: &S, cx: &mut Cx<S>, layer: &mut Layer<S>) -> DatePickerParts {
        let wiring = &self.wiring;
        let model = &(wiring.lens.read)(s).1.model;
        let range = model.is_range();
        let input = self.input(s, layer, false);
        let end_input = range.then(|| self.input(s, layer, true));
        let name = wiring.trigger_name(s);
        let dir = layer.direction();
        let trigger = if model.calendar().disabled() {
            let view = TriggerView {
                name: &name,
                value: None,
                open: false,
                disabled: true,
            };
            (self.trigger)(s, &view)
                .key(wiring.keys.owner())
                .role("button")
                .label(name.clone())
                .disabled(true)
        } else {
            let (render, surface) = (self.trigger.clone(), self.surface.clone());
            let popover = wiring
                .popover()
                .trigger(move |s, t| render(s, t))
                .surface(move |s| surface(s))
                .placement(self.placement);
            let popover = match self.transition {
                Some(transition) => popover.transition(transition),
                None => popover,
            };
            popover.view(s, cx, &name, layer, |s, cx, _| {
                let calendar = self.calendar.view(s, cx, dir);
                let presets = self.preset_buttons(s);
                (self.layout)(s, DatePickerPopup { calendar, presets })
            })
        };
        DatePickerParts {
            input,
            end_input,
            trigger,
            clear: self.clear_button(s),
            hint: text(wiring.hint(s)).key(wiring.keys.part("hint")),
        }
    }

    /// Sets the value, as a user could pick it, dropping typed text and a range's waiting start,
    /// and calls nothing back. Refused, changing nothing, as
    /// [`ui_behaviors::DatePicker::set_value`] refuses.
    pub fn set_value(&self, s: &mut S, value: Value) -> Result<(), Refused> {
        self.wiring
            .apply(s, |model, _, days| model.set_value(value, days))
            .map(drop)
    }

    /// Disables or enables the picker: disabled, its fields, trigger and Clear take no focus,
    /// and nothing is picked.
    pub fn set_disabled(&self, s: &mut S, disabled: bool) {
        (self.wiring.lens.split)(s)
            .1
            .model
            .calendar_mut()
            .set_disabled(disabled);
    }

    /// Makes the picker read-only, or editable again: its fields take no typing, its calendar
    /// picks nothing, and Clear is disabled.
    pub fn set_read_only(&self, s: &mut S, read_only: bool) {
        (self.wiring.lens.split)(s)
            .1
            .model
            .calendar_mut()
            .set_read_only(read_only);
    }

    fn input(&self, s: &S, layer: &Layer<S>, end: bool) -> El {
        let wiring = &self.wiring;
        let state = &(wiring.lens.read)(s).1;
        let model = &state.model;
        let at = usize::from(end);
        let shown = wiring.shown(s, end);
        // A value from elsewhere, as a pick in the calendar, shows at once: the editor catches up
        // as the field takes focus.
        let fresh;
        let editor = match state.editors[at].text == shown {
            true => &state.editors[at],
            false => {
                fresh = TextEdit::new(shown);
                &fresh
            }
        };
        let words = &wiring.words;
        let name = match (model.is_range(), end) {
            (false, _) => (words.field)(s),
            (true, false) => (words.start)(s),
            (true, true) => (words.end)(s),
        };
        let calendar = model.calendar();
        let lens = wiring.lens;
        let (change, key, focus) = (wiring.clone(), wiring.clone(), wiring.clone());
        let field = (self.field)(s, text_input(editor, self.style).single_line())
            .key(wiring.input_key(end))
            .label(name)
            .description(wiring.hint(s))
            .invalid(
                model.invalid(end) || wiring.with_days(s, |days| model.holds_blocked(end, days)),
            )
            .disabled(calendar.disabled())
            .read_only(calendar.read_only())
            .on_edit(move |s: &mut S| &mut (lens.split)(s).1.editors[usize::from(end)])
            .on_input_change(move |s: &mut S, _: &mut Tx| change.edited(s, end));
        layer
            .field(field)
            .chain_on_input_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                key.key(s, end, ev, tx)
            })
            .chain_on_focus_change(move |s: &mut S, focused, tx: &mut Tx| match focused {
                // The editor catches up on a value from elsewhere before the user edits it.
                true => focus.write_editors(s),
                false => focus.commit(s, end, tx),
            })
    }

    fn preset_buttons(&self, s: &S) -> Vec<El> {
        let Some(presets) = &self.presets else {
            return Vec::new();
        };
        let wiring = &self.wiring;
        let model = &(wiring.lens.read)(s).1.model;
        presets(s)
            .into_iter()
            .enumerate()
            .map(|(i, (label, value))| {
                let pickable = wiring.with_days(s, |days| model.can_pick(&value, days));
                let view = PresetView {
                    label: &label,
                    pressed: model.holds(&value),
                    disabled: !pickable,
                };
                let button = (self.preset)(s, &view)
                    .key(wiring.keys.part(&format!("preset/{i}")))
                    .role("button")
                    .label(label.clone())
                    .checked(view.pressed)
                    .focusable(pickable)
                    .disabled(!pickable);
                if !pickable {
                    return button;
                }
                let wiring = wiring.clone();
                // Return presses the preset, not the form's default button.
                button
                    .press_on_return()
                    .on_press(move |s: &mut S, tx: &mut Tx| {
                        if let Ok(out) =
                            wiring.apply(s, |model, _, days| model.pick(value.clone(), days))
                        {
                            wiring.report(s, out, tx);
                        }
                    })
            })
            .collect()
    }

    fn clear_button(&self, s: &S) -> El {
        let wiring = &self.wiring;
        let calendar = (wiring.lens.read)(s).1.model.calendar();
        let locked = calendar.disabled() || calendar.read_only();
        let look = match &self.clear {
            Some(render) => render(s),
            None => text((wiring.words.clear)(s)),
        };
        let button = look
            .key(wiring.keys.part("clear"))
            .role("button")
            .label((wiring.words.clear)(s))
            .focusable(!locked)
            .disabled(locked);
        if locked {
            return button;
        }
        let wiring = wiring.clone();
        // Return presses Clear, not the form's default button.
        button
            .press_on_return()
            .on_press(move |s: &mut S, tx: &mut Tx| {
                if let Ok(out) = wiring.apply(s, |model, _, days| model.clear(days)) {
                    wiring.report(s, out, tx);
                }
                let ring = tx.by_keys();
                tx.focus(wiring.input_key(false), ring);
            })
    }
}

impl<S: 'static> Wiring<S> {
    fn input_key(&self, end: bool) -> String {
        self.keys.part(if end { "end-input" } else { "input" })
    }

    fn day_key(&self, d: Date) -> String {
        self.keys.part(&format!("d/{d}"))
    }

    /// The popover, as far as opening and closing it needs: the day focus goes to and the
    /// dialog's name.
    fn popover(&self) -> Popover<S> {
        let (opening, words, lens) = (self.clone(), self.words, self.lens);
        Popover::new(self.keys.owner(), self.window)
            .initial_focus(move |s: &mut S, tx: &mut Tx| opening.open(s, tx))
            .label(move |s| (words.dialog)(s, (lens.read)(s).1.model.is_range()))
    }

    fn with_days<R>(&self, s: &S, f: impl FnOnce(&Days<'_>) -> R) -> R {
        let unavailable = |d: Date| self.unavailable.as_ref().is_some_and(|f| f(s, d));
        f(&Days {
            today: self.today.as_ref().and_then(|f| f(s)),
            unavailable: &unavailable,
        })
    }

    /// Runs `f` on a copy of the model, since the reader and the days read `s` while the model
    /// changes. The fields catch up after.
    fn apply<R>(
        &self,
        s: &mut S,
        f: impl FnOnce(&mut Model, &dyn Fn(&str) -> Option<Date>, &Days<'_>) -> R,
    ) -> R {
        let mut model = (self.lens.read)(s).1.model.clone();
        let out = {
            let s: &S = s;
            let read = |text: &str| self.parse(s, text);
            self.with_days(s, |days| f(&mut model, &read, days))
        };
        (self.lens.split)(s).1.model = model;
        self.write_editors(s);
        out
    }

    fn report(&self, s: &mut S, out: Outcome, tx: &mut Tx) {
        if let (Some(value), Some(change)) = (&out.value, &self.change) {
            change(s, value, tx);
        }
        if out.close {
            Popover::new(self.keys.owner(), self.window).dispatch(
                s,
                Input::Close(CloseReason::Selection),
                tx,
            );
        }
    }

    fn format(&self, s: &S, d: Date) -> String {
        match (&self.format, self.numeric) {
            (Some(format), _) => format(s, d),
            (None, Some((order, sep))) => format_numeric(d, order, sep),
            (None, None) => d.to_string(),
        }
    }

    fn parse(&self, s: &S, text: &str) -> Option<Date> {
        match (&self.parse, self.numeric) {
            (Some(parse), _) => parse(s, text),
            (None, Some((order, _))) => {
                let shown = (self.lens.read)(s).1.model.calendar().month().first();
                let reference = self.today.as_ref().and_then(|f| f(s)).unwrap_or(shown);
                parse_numeric(text, order, reference)
            }
            (None, None) => Date::parse_iso(text.trim()),
        }
    }

    fn hint(&self, s: &S) -> String {
        match (&self.hint, self.numeric) {
            (Some(hint), _) => hint(s),
            (None, Some((order, sep))) => {
                let fields = match order {
                    FieldOrder::Dmy => ["DD", "MM", "YYYY"],
                    FieldOrder::Mdy => ["MM", "DD", "YYYY"],
                    FieldOrder::Ymd => ["YYYY", "MM", "DD"],
                };
                fields.join(&sep.to_string())
            }
            (None, None) => "YYYY-MM-DD".to_owned(),
        }
    }

    fn trigger_name(&self, s: &S) -> String {
        let model = &(self.lens.read)(s).1.model;
        let dialog = (self.words.dialog)(s, model.is_range());
        let dates: Vec<String> = match model.calendar().value() {
            Value::Single(Some(d)) => vec![(self.date_words)(s, *d)],
            Value::Range(Some((start, end))) => {
                vec![(self.date_words)(s, *start), (self.date_words)(s, *end)]
            }
            _ => Vec::new(),
        };
        (self.words.trigger)(s, &dialog, &dates)
    }

    /// What the start field (`end` false) or the end field shows: its typed text, else its date.
    fn shown(&self, s: &S, end: bool) -> String {
        let model = &(self.lens.read)(s).1.model;
        match model.text(end) {
            Some(text) => text.to_owned(),
            None => model
                .date_at(end)
                .map(|d| self.format(s, d))
                .unwrap_or_default(),
        }
    }

    fn write_editors(&self, s: &mut S) {
        let shown = [false, true].map(|end| self.shown(s, end));
        let editors = &mut (self.lens.split)(s).1.editors;
        for (editor, shown) in editors.iter_mut().zip(shown) {
            if editor.text != shown {
                editor.replace_text(shown);
            }
        }
    }

    fn edited(&self, s: &mut S, end: bool) {
        let state = (self.lens.split)(s).1;
        let text = state.editors[usize::from(end)].text.clone();
        state.model.set_text(end, &text);
    }

    fn commit(&self, s: &mut S, end: bool, tx: &mut Tx) {
        let out = self.apply(s, |model, read, days| model.commit(end, read, days));
        self.report(s, out, tx);
    }

    fn key(&self, s: &mut S, end: bool, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let state = &(self.lens.read)(s).1;
        if state.editors[usize::from(end)].is_composing() {
            return false;
        }
        let Some(press) = keys::press(ev, tx) else {
            return false;
        };
        let open = (self.window.read)(s).is_open(self.keys.id());
        match state.model.input_key(&press, open) {
            // Enter goes on, as a form's default button hears it.
            InputKey::Commit => {
                self.commit(s, end, tx);
                false
            }
            InputKey::Open => {
                let open = Input::Open(Opener::Keyboard(OpeningKey::AltDown));
                self.popover().dispatch(s, open, tx);
                true
            }
            InputKey::Pass => false,
        }
    }

    fn open(&self, s: &mut S, tx: &mut Tx) -> Option<String> {
        let out = self.apply(s, |model, read, days| model.open(read, days));
        let focus = out.focus;
        self.report(s, out, tx);
        focus.map(|d| self.day_key(d))
    }
}
