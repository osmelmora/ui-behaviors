use std::borrow::Cow;
use std::fmt::Display;
use std::num::NonZeroUsize;
use std::rc::Rc;

use rune::{
    Align, Cx, El, HasPopup, KeyEvent, Pick, PointerButton, PointerEvent, Side, Transition, Tx,
    col, row, text,
};
use ui_behaviors::menu::{Input as MenuInput, Invocation, Level, PointerInput, Target};
use ui_behaviors::menubar::{Input, Outcome, Press};
use ui_behaviors::overlay::Within;
use ui_behaviors::popup::{Change, CloseReason, OutsideTarget, Popup, ReturnTarget};
use ui_behaviors::{
    Effect, KeyPress, LayoutDirection, MenuCollection, Menubar as State, Orientation, Point,
};

use crate::keys::{self, Keys, rune_dir};
use crate::layer::{self, Layer, Window};
use crate::lens::Lens;
use crate::menu::{
    self, Drive, Focused, ItemRenderer, MenuItemView, MenuLook, OnInvoke, OpenedFrom, Release,
    RowElement,
};
use crate::popup::{self, Placement, ReturnTo, Spot};

const PAGE: NonZeroUsize = NonZeroUsize::new(10).unwrap();

/// A vertical bar's menu opens beside its item, on the side the layout runs toward.
const BESIDE_THE_ITEM: Placement = Placement {
    side: Side::Right,
    align: Align::Start,
    gap: 4.0,
};

/// One item of the bar, for the kit's renderer. The kit returns the item's `El` with its
/// visuals; the adapter adds key, role, name, position, expanded state, disabled, the Tab stop,
/// focus and handlers to that element.
#[non_exhaustive]
pub struct MenubarItemView<'a, K> {
    /// The item's place among the bar's items, from 0.
    pub index: usize,
    /// The item's key.
    pub key: &'a K,
    /// Its label. The adapter already sets it as the item's accessible name.
    pub label: Cow<'a, str>,
    /// Its menu is open.
    pub open: bool,
    /// It reads as disabled, as does every item of a disabled bar. It still takes focus.
    pub disabled: bool,
    /// The axis the bar's items run along.
    pub orientation: Orientation,
}

type RenderItem<S, K> = Rc<dyn for<'a> Fn(&S, &MenubarItemView<'a, K>) -> El>;

/// A menubar over the rows `C` in the app's root state `S`, its state a
/// [`ui_behaviors::Menubar`] the app stores. A cheap descriptor: build it where needed.
///
/// The bar is a `menubar` named by the view, and each row of `C` that is an item is a
/// `menuitem` of it, in order, with its place among the items. A row that opens a submenu is a
/// bar item with a menu: it says so, says whether its menu is open, and controls the menu while
/// it shows. One item is the bar's Tab stop, and the rest take focus from the arrows, typed
/// text, the pointer and assistive technology. A disabled item takes focus and reads as
/// disabled. A group header or a separator row of the bar is left out.
///
/// The open menu is a `menu` named by its item, anchored below the item in a horizontal bar and
/// beside it in a vertical one, mounted through the [`Layer`]. It is the menu a
/// [`MenuButton`](crate::MenuButton) opens: the same items, submenus, keys, hover, checked state
/// and `on_invoke`. [`ui_behaviors::menubar`] says what every key and the pointer do, on the bar
/// and in the menu.
///
/// **The bar is modal while a menu is open.** Rune keeps one handler for its `modal`, and a
/// modal leaves everything outside it inert. So the bar itself takes the modal while a menu is
/// open: its items and the menu stay live, for the pointer moving to another item and for a
/// press on one, and everything else is inert to the pointer and the keyboard. A press outside,
/// or on the bar between and beside its items, closes the menu and reaches nothing, as vercel's
/// default `modal: "pointer"` does.
///
/// **Where it differs from vercel.** Rune also hides everything outside the bar from assistive
/// technology while the bar is modal, where vercel's `"pointer"` leaves the page readable: a
/// screen reader reads only the bar and its menu until the menu closes. Rune's modal is both
/// the pointer's scope and the accessibility tree's mask, and a fix needs a pointer scope apart
/// from the mask. A press on an item opens its menu as the mouse button goes down
/// (`El::press_on_down`). Rune reports the release as a move with no button held to each
/// element under its point that hears moves. The menu item under that point hears it and runs
/// in its own handler, so `on_invoke` gets that handler's `Tx`. A release over no menu item
/// ends the press after the handler, as Rune's hit test on the last frame drawn finds no item
/// there. A release on the inert page reaches no handler: the next such move over the bar or
/// the menu ends the press, after the pointer left their items, and runs nothing.
///
/// **Handlers.** On each item element the kit returns, the adapter sets `on_key`,
/// `on_press_tx` with `press_on_down`, `on_focus_change`, `on_pointer_move_local` and
/// `on_hover_change`, and replaces any the kit set. A key that reaches a disabled item and would
/// open its menu is consumed, so Rune's default button never sees its Enter.
///
/// Each item's element key is `scope/row/` followed by its key's `Display` text, as in every
/// adapter in this crate. Keys must display uniquely across the bar and its menus.
pub struct Menubar<S, C: MenuCollection + ?Sized> {
    wiring: Wiring<S, C>,
    look: MenuLook<S, C::Key, C::Group>,
    item: RenderItem<S, C::Key>,
    placement: Option<Placement>,
}

impl<S: 'static, C> Menubar<S, C>
where
    C: MenuCollection + ?Sized + 'static,
    C::Key: Display + 'static,
    C::Group: 'static,
{
    /// `scope` keys the bar and prefixes its items' and menus' keys; unique in the window.
    pub fn new(
        scope: &'static str,
        window: Window<S>,
        lens: Lens<S, C, State<C::Key, C::Group>>,
    ) -> Self {
        Menubar {
            wiring: Wiring {
                keys: Keys::new(scope),
                window,
                lens,
                invoke: None,
            },
            look: MenuLook::default(),
            item: Rc::new(|_, item| text(item.label.to_string())),
            placement: None,
        }
    }

    /// The kit's visuals for one bar item. It paints [`MenubarItemView::open`] and
    /// [`MenubarItemView::disabled`]. Default: the label as text.
    pub fn item(
        mut self,
        render: impl Fn(&S, &MenubarItemView<'_, C::Key>) -> El + 'static,
    ) -> Self {
        self.item = Rc::new(render);
        self
    }

    /// The kit's box for each menu and submenu; see
    /// [`MenuButton::surface`](crate::MenuButton::surface).
    pub fn surface(mut self, render: impl Fn(&S) -> El + 'static) -> Self {
        self.look.surface = Rc::new(render);
        self
    }

    /// The kit's visuals for one menu item, at any level; see
    /// [`MenuButton::item`](crate::MenuButton::item).
    pub fn menu_item(
        mut self,
        render: impl Fn(&S, &MenuItemView<'_, C::Key, C::Group>) -> El + 'static,
    ) -> Self {
        self.look.item = ItemRenderer::Kit(Rc::new(render));
        self
    }

    /// Where a menu sits against its bar item. Default: below it, aligned at its start, in a
    /// horizontal bar, and beside it, on the side the layout runs toward, in a vertical one. A
    /// submenu sits beside its row.
    pub fn placement(mut self, placement: Placement) -> Self {
        self.placement = Some(placement);
        self
    }

    /// The menus' motion; see [`Select::transition`](crate::Select::transition).
    pub fn transition(mut self, transition: Transition) -> Self {
        self.look.transition = Some(transition);
        self
    }

    /// Called once for each menu item the user activates, at any level, after the bar's own
    /// state changed and before focus returns: focus the callback asks for wins. Not called
    /// for the `Set…` inputs, nor for a submenu item. Its `Tx` is the one Rune gave the
    /// handler that heard the activation, a key's, a press's or a release's, with that
    /// frame's clock and focus.
    pub fn on_invoke(
        mut self,
        invoke: impl Fn(&mut S, Invocation<C::Key, C::Group>, &mut Tx) + 'static,
    ) -> Self {
        self.wiring.invoke = Some(Rc::new(invoke));
        self
    }

    /// The bar named `name`, to place in the page; while a menu is open, it goes into `layer`.
    /// The bar is laid out in the layer's direction, [`Layer::direction`], and its arrows read
    /// by it. `cx` pins `S` to the view's root state.
    pub fn view(&self, s: &S, cx: &Cx<S>, name: &str, layer: &mut Layer<S>) -> El {
        let wiring = &self.wiring;
        let keys = wiring.keys;
        let (rows, state) = (wiring.lens.read)(s);
        let (within, dir) = (layer.within(), layer.direction());
        let popup = layer
            .overlays(s)
            .popup(keys.id(), State::<C::Key, C::Group>::policy());
        layer.site(keys.owner(), false);
        let open = state.open_item(rows, &popup);
        let stop = state.stop(rows);
        let orientation = state.orientation();
        let items: Vec<usize> = (0..rows.len())
            .filter(|&i| state.is_item(rows, i))
            .collect();
        let bar_items = items.iter().enumerate().map(|(place, &i)| {
            let at = Place {
                index: i,
                place,
                count: items.len(),
                open: open == Some(i),
                stop: stop == Some(i),
            };
            self.bar_item(s, rows, state, at, within, dir)
        });
        let on_move = wiring.clone();
        let bar = match orientation {
            Orientation::Horizontal => row(),
            Orientation::Vertical => col(),
        }
        .key(keys.owner())
        .role("menubar")
        .label(name)
        .orientation(match orientation {
            Orientation::Horizontal => rune::Orientation::Horizontal,
            Orientation::Vertical => rune::Orientation::Vertical,
        })
        .dir(rune_dir(dir))
        .children(bar_items)
        .on_pointer_move_local(move |s: &mut S, ev, tx: &mut Tx| {
            let at = Point::from_f32([ev.window_x, ev.window_y]);
            menu::pointer_moved(&on_move, s, tx, within, &ev, PointerInput::Moved(at));
        });
        let Some(open) = open else {
            return bar;
        };
        self.push_menu(s, cx, &popup, within, keys.row(&rows.key(open)), layer);
        let (on_strip, on_dismiss) = (wiring.clone(), wiring.clone());
        // Vercel's bar names no action for assistive technology. A double press handler makes
        // the bar a press's target with no action, and the press observer closes the menu
        // when the press lands on the bar itself, between and beside its items.
        let bar = bar
            .preserve_focus_on_press(true)
            .on_double_press(|_: &mut S| {})
            .on_any_press(move |_: &mut S, button, p: PointerEvent, tx: &mut Tx| {
                if button == PointerButton::Primary {
                    on_strip.press_on_the_strip(tx, within, p);
                }
            });
        popup::modal(
            bar,
            wiring.spot(within),
            move |s: &mut S, reason, tx: &mut Tx| {
                on_dismiss.apply(s, within, Input::Close(reason), tx)
            },
        )
    }

    /// Moves focus to the item that holds the bar's Tab stop, as a shortcut such as F10 does in
    /// a desktop app. Call it from a handler. Returns `false`, moving nothing, when the bar has
    /// no item.
    pub fn focus(&self, s: &S, tx: &mut Tx) -> bool {
        let (rows, state) = (self.wiring.lens.read)(s);
        let Some(stop) = state.stop(rows) else {
            return false;
        };
        let item = self.wiring.keys.row(&rows.key(stop));
        tx.focus(item.clone(), true);
        tx.scroll_into_view(item);
        true
    }

    /// For a Rune handler of the app's: open an item's menu, close it, set checked state,
    /// disable the bar. Carries out the focus the transition asks for, and calls `on_invoke`
    /// only for a user's activation.
    ///
    /// A menu opened by `Input::Open` gives focus back as it closes to the element that held
    /// focus at the open, as vercel's does: a bar item, or any element of the app's, whatever
    /// its key. A row or the surface of a menu open then, matched by its exact key, leaves
    /// with that menu, and an `Input::OpenFrom` that names one is an `Input::Open`: focus goes
    /// to the closed menu's item instead, as it does when the element is gone by the close.
    /// Rune names that element by its own key, which [`Tx::focused`] reports and [`Tx::focus`]
    /// takes: of elements keyed alike, focus goes back to the first one Rune shows.
    pub fn dispatch(&self, s: &mut S, input: Input<C::Key>, tx: &mut Tx) {
        let wiring = &self.wiring;
        let within = (wiring.window.read)(s)
            .site(wiring.keys.owner())
            .map_or(Within::PAGE, |site| site.within);
        let stays = |element: &str| !wiring.in_an_open_menu(s, element);
        let focused = tx
            .focused()
            .filter(|key| !keys::is_unkeyed(key) && stays(key));
        let input = match (input, focused) {
            (Input::Open { item, by }, Some(element)) => Input::OpenFrom {
                item,
                by,
                element: element.to_owned(),
            },
            (Input::OpenFrom { item, by, element }, _) if !stays(&element) => {
                Input::Open { item, by }
            }
            (input, _) => input,
        };
        wiring.apply(s, within, input, tx)
    }

    fn bar_item(
        &self,
        s: &S,
        rows: &C,
        state: &State<C::Key, C::Group>,
        at: Place,
        within: Within,
        dir: LayoutDirection,
    ) -> El {
        let keys = self.wiring.keys;
        let key = rows.key(at.index);
        let id = keys.row(&key);
        let disabled = state.item_disabled(rows, at.index);
        let view = MenubarItemView {
            index: at.place,
            key: &key,
            label: rows.label(at.index),
            open: at.open,
            disabled,
            orientation: state.orientation(),
        };
        let item = (self.item)(s, &view)
            .key(id.clone())
            .role("menuitem")
            .label(view.label.to_string())
            .position_in_set(at.place + 1, at.count);
        let item = match state.has_menu(rows, at.index) {
            true => item
                .has_popup(HasPopup::Menu)
                .expanded(at.open)
                .controls(keys.submenu(&key)),
            false => item,
        };
        let wiring = &self.wiring;
        let (on_key, on_focus, on_move, on_leave) = (
            wiring.clone(),
            wiring.clone(),
            wiring.clone(),
            wiring.clone(),
        );
        let (keyed, focused, moved_over, left) =
            (key.clone(), key.clone(), key.clone(), key.clone());
        let item = item
            .focusable(true)
            .aria_disabled(disabled)
            .tab_index(if at.stop { 0 } else { -1 })
            .on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                on_key.bar_key(s, tx, within, &keyed, ev, dir)
            })
            .on_focus_change(move |s: &mut S, now: bool, _: &mut Tx| {
                let (rows, state) = (on_focus.lens.split)(s);
                match now {
                    true => state.focused(rows, &focused),
                    false => state.blurred(&focused),
                }
            })
            .on_pointer_move_local(move |s: &mut S, ev, tx: &mut Tx| {
                let input = PointerInput::Over {
                    row: moved_over.clone(),
                    at: Point::from_f32([ev.window_x, ev.window_y]),
                };
                menu::pointer_moved(&on_move, s, tx, within, &ev, input);
            })
            .on_hover_change(move |s: &mut S, inside: bool, tx: &mut Tx| match inside {
                true => tx.live_only(),
                false => menu::pointer_left(&on_leave, s, tx, within, left.clone()),
            });
        if disabled {
            return item;
        }
        let on_press = wiring.clone();
        item.press_on_down()
            .on_press_tx(move |s: &mut S, tx: &mut Tx| {
                let how = match tx.press_point() {
                    Some(_) => Press::Pointer { now: tx.clock() },
                    None => Press::Assistive,
                };
                on_press.run(s, tx, within, |rows, state, popup| {
                    state.press(rows, popup, &key, how)
                });
            })
    }

    /// `item` is the open menu's bar item, where focus in a menu that leaves goes when nothing
    /// else takes it.
    fn push_menu(
        &self,
        s: &S,
        cx: &Cx<S>,
        popup: &Popup,
        within: Within,
        item: String,
        layer: &mut Layer<S>,
    ) {
        let wiring = &self.wiring;
        let keys = wiring.keys;
        let (rows, state) = (wiring.lens.read)(s);
        let levels = state.levels(rows, popup);
        let placement = self.placement.unwrap_or(match state.orientation() {
            Orientation::Horizontal => Placement::default(),
            Orientation::Vertical => BESIDE_THE_ITEM,
        });
        let drive: Rc<dyn Drive<S, C::Key>> = Rc::new(wiring.clone());
        let surfaces = menu::open_surfaces(
            &self.look,
            drive,
            keys,
            s,
            cx,
            state.menu(),
            &levels,
            within,
            OpenedFrom::Bar,
            placement,
            layer,
        );
        let mut surfaces = surfaces
            .into_iter()
            .map(|surface| surface.focus_return(item.clone()));
        let Some(menu) = surfaces.next() else {
            return;
        };
        let mut inside = layer.nest(
            keys.id(),
            Rc::new(|_: &mut S, _: &KeyEvent, _: &mut Tx| false),
        );
        for submenu in surfaces {
            inside.overlay(submenu);
        }
        let answer = wiring.clone();
        let ticker = layer::ticker(wiring.window, s, keys, move |s: &mut S, tx: &mut Tx| {
            answer.tick(s, tx, within)
        });
        if let Some(ticker) = ticker {
            inside.overlay(ticker);
        }
        layer.push_nonmodal(menu, inside);
    }
}

#[derive(Clone, Copy)]
struct Place {
    index: usize,
    place: usize,
    count: usize,
    open: bool,
    stop: bool,
}

struct Told {
    consume: bool,
    changed: bool,
}

struct Wiring<S, C: MenuCollection + ?Sized> {
    keys: Keys,
    window: Window<S>,
    lens: Lens<S, C, State<C::Key, C::Group>>,
    invoke: Option<OnInvoke<S, C::Key, C::Group>>,
}

impl<S, C: MenuCollection + ?Sized> Clone for Wiring<S, C> {
    fn clone(&self) -> Self {
        Wiring {
            keys: self.keys,
            window: self.window,
            lens: self.lens,
            invoke: self.invoke.clone(),
        }
    }
}

impl<S: 'static, C> Wiring<S, C>
where
    C: MenuCollection + ?Sized,
    C::Key: Display,
{
    fn apply(&self, s: &mut S, within: Within, input: Input<C::Key>, tx: &mut Tx) {
        self.run(s, tx, within, |rows, state, popup| {
            state.apply(rows, popup, input)
        });
    }

    fn bar_key(
        &self,
        s: &mut S,
        tx: &mut Tx,
        within: Within,
        on: &C::Key,
        ev: &KeyEvent,
        dir: LayoutDirection,
    ) -> bool {
        let Some(press) = keys::press(ev, tx) else {
            return false;
        };
        let told = self.run(s, tx, within, |rows, state, popup| {
            state.on_bar_key(rows, popup, on, &press, dir)
        });
        told.consume
    }

    fn tick(&self, s: &mut S, tx: &mut Tx, within: Within) {
        let now = tx.clock();
        let told = self.run(s, tx, within, |rows, state, popup| {
            state.tick(rows, popup, now)
        });
        if !told.changed {
            tx.live_only();
        }
    }

    fn spot(&self, within: Within) -> Spot<S> {
        Spot {
            window: self.window,
            id: self.keys.id(),
            policy: State::<C::Key, C::Group>::policy(),
            within,
        }
    }

    fn run<F>(&self, s: &mut S, tx: &mut Tx, within: Within, drive: F) -> Told
    where
        F: FnOnce(&C, &mut State<C::Key, C::Group>, &mut Popup) -> Outcome<C::Key, C::Group>,
    {
        let now = tx.clock();
        self.run_at(s, tx, within, now, drive)
    }

    /// [`Wiring::run`] at `now`, for a callback Rune runs after a handler: its `Tx` reads no
    /// clock.
    fn run_at<F>(&self, s: &mut S, tx: &mut Tx, within: Within, now: f64, drive: F) -> Told
    where
        F: FnOnce(&C, &mut State<C::Key, C::Group>, &mut Popup) -> Outcome<C::Key, C::Group>,
    {
        let (out, wake) = popup::transact(s, now, self.spot(within), |s, popup| {
            let (rows, state) = (self.lens.split)(s);
            let out = drive(rows, state, popup);
            (out, state.next_wake(popup))
        });
        (self.window.write)(s).tick_at(self.keys.id(), wake, now);
        if let Some(due) = wake {
            tx.wake_at(due);
        }
        self.deliver(s, tx, out)
    }

    fn deliver(&self, s: &mut S, tx: &mut Tx, out: Outcome<C::Key, C::Group>) -> Told {
        let element = |target: &Target<C::Key>| match target {
            Target::Surface => self.keys.popup(),
            Target::Submenu(item) => self.keys.submenu(item),
            Target::Item(key) => self.keys.row(key),
        };
        for effect in out.effects {
            match effect {
                Effect::Focus { target, visible } => tx.focus(element(&target), visible),
                Effect::Reveal { target } => tx.scroll_into_view(element(&target)),
                _ => {}
            }
        }
        if let (Some(Change::Closed { opened_by, reason }), Some(trigger)) =
            (out.popup, &out.trigger)
        {
            let policy = State::<C::Key, C::Group>::policy();
            let plan = policy.return_plan(opened_by, reason, tx.by_keys());
            let item = self.keys.row(trigger);
            let to = match (plan.target, out.opened_from) {
                (ReturnTarget::ContinueTab(_), _) | (_, None) => item,
                (_, Some(element)) => element,
            };
            popup::carry_plan(tx, ReturnTo::Trigger(&to), plan);
        }
        if let (Some(invocation), Some(invoke)) = (out.invocation, &self.invoke) {
            invoke(s, invocation, tx);
        }
        Told {
            consume: out.consume,
            changed: out.changed,
        }
    }
}

impl<S: 'static, C> Wiring<S, C>
where
    C: MenuCollection + ?Sized + 'static,
    C::Key: Display + 'static,
    C::Group: 'static,
{
    /// A release heard around the items, on the bar or a menu's surface. After this handler,
    /// Rune's hit test on the last frame drawn finds what is under `at`: over a row of an open
    /// menu, that row hears the same move and runs the release itself; over anything else,
    /// the release ends the press here, where nothing it runs reaches the app.
    fn release_around_the_items(&self, tx: &mut Tx, within: Within, at: Point) {
        let now = tx.clock();
        let wiring = self.clone();
        let off_the_rows = move |s: &mut S, hit: Option<rune::Picked>, tx: &mut Tx| {
            let row = hit.and_then(|hit| hit.data::<RowElement>().map(|row| row.0.clone()));
            if row.is_some_and(|row| wiring.in_an_open_menu(s, &row)) {
                return;
            }
            wiring.run_at(s, tx, within, now, |rows, state, popup| {
                state.release(rows, popup, None, now)
            });
        };
        let pick = Pick::new().interactive(true);
        tx.element_at_with(at.x as f32, at.y as f32, pick, off_the_rows);
    }

    fn press_on_the_strip(&self, tx: &mut Tx, within: Within, p: PointerEvent) {
        let now = tx.clock();
        let wiring = self.clone();
        let on_the_bar = move |s: &mut S, hit: Option<rune::Picked>, tx: &mut Tx| {
            if hit.is_some_and(|hit| hit.key() == Some(wiring.keys.owner())) {
                let outside = CloseReason::OutsidePress(OutsideTarget::NonFocusable);
                wiring.run_at(s, tx, within, now, |rows, state, popup| {
                    state.apply(rows, popup, Input::Close(outside))
                });
            }
        };
        let pick = Pick::new().interactive(true);
        tx.element_at_with(p.window_x, p.window_y, pick, on_the_bar);
    }
}

impl<S: 'static, C> Wiring<S, C>
where
    C: MenuCollection + ?Sized,
    C::Key: Display,
{
    /// Whether `element` is, by its exact key, a row or the surface of a menu open now: it
    /// leaves as that menu closes. O(rows of the open menus).
    fn in_an_open_menu(&self, s: &S, element: &str) -> bool {
        let popup =
            (self.window.read)(s).popup(self.keys.id(), State::<C::Key, C::Group>::policy());
        let (rows, state) = (self.lens.read)(s);
        state.levels(rows, &popup).iter().any(|open| {
            let surface = match &open.level {
                Level::Root => self.keys.popup(),
                Level::Sub(item) => self.keys.submenu(item),
            };
            surface == element
                || (0..open.rows.len()).any(|i| self.keys.row(&open.rows.key(i)) == element)
        })
    }
}

impl<S: 'static, C> Drive<S, C::Key> for Wiring<S, C>
where
    C: MenuCollection + ?Sized + 'static,
    C::Key: Display + 'static,
    C::Group: 'static,
{
    fn apply(&self, s: &mut S, within: Within, input: MenuInput<C::Key>, tx: &mut Tx) {
        let input = match input {
            MenuInput::Activate(key) => Input::Activate(key),
            MenuInput::LaidOut { level, rect } => Input::LaidOut { level, rect },
            _ => return,
        };
        Wiring::apply(self, s, within, input, tx)
    }

    fn pointer(&self, s: &mut S, tx: &mut Tx, within: Within, input: PointerInput<C::Key>) -> bool {
        let now = tx.clock();
        let told = self.run(s, tx, within, |rows, state, popup| {
            state.pointer(rows, popup, input, now)
        });
        told.changed
    }

    fn released(
        &self,
        s: &mut S,
        tx: &mut Tx,
        within: Within,
        at: Point,
        over: Option<&C::Key>,
    ) -> Release {
        let popup =
            (self.window.read)(s).popup(self.keys.id(), State::<C::Key, C::Group>::policy());
        if !(self.lens.read)(s).1.awaits_release(&popup) {
            return Release::NotAwaited;
        }
        let Some(item) = over else {
            self.release_around_the_items(tx, within, at);
            return Release::Later;
        };
        let now = tx.clock();
        let told = self.run(s, tx, within, |rows, state, popup| {
            state.release(rows, popup, Some(item), now)
        });
        Release::Ran {
            changed: told.changed,
        }
    }

    fn key(
        &self,
        s: &mut S,
        tx: &mut Tx,
        within: Within,
        level: &Level<C::Key>,
        focused: Focused<C::Key>,
        press: &KeyPress<'_>,
        dir: LayoutDirection,
    ) -> bool {
        let told = self.run(s, tx, within, |rows, state, popup| {
            if let Some(row) = focused.observed() {
                state.observe_focus(rows, popup, level, row);
            }
            state.on_menu_key(rows, popup, level, press, PAGE, dir)
        });
        told.consume
    }
}
