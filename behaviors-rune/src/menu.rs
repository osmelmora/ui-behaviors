use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt::Display;
use std::num::NonZeroUsize;
use std::rc::Rc;

use behaviors::menu::{
    Input, Invocation, ItemKind, Level, OpenLevel, Outcome, PointerInput, Target,
};
use behaviors::overlay::Within;
use behaviors::popup::{Opener, Popup};
use behaviors::safe_area::{Point, Rect};
use behaviors::{Effect, LayoutDirection, Menu as State, MenuCollection};
use rune::{Align, Color, Cx, El, KeyEvent, Side, Transition, Tx, el, text};

use crate::keys::{self, Keys};
use crate::layer::{self, Layer, LayerError, Window};
use crate::lens::Lens;
use crate::popup::{self, Placement, RenderTrigger, ReturnTo, Spot, TriggerView};
use crate::tooltip::{self, Tooltip};

const PAGE: NonZeroUsize = NonZeroUsize::new(10).unwrap();

/// A submenu sits beside the row that opens it, on the side the layout runs toward.
const BESIDE_ITS_ROW: Placement = Placement {
    side: Side::Right,
    align: Align::Start,
    gap: 0.0,
};

/// One item of any level, for the kit's item renderer. The kit returns the item's `El` with
/// its visuals (label, check mark, submenu arrow, shortcut hint); the adapter adds key, role,
/// name, checked or expanded state, disabled, position, focus and handlers to that element.
///
/// The renderer paints `active`. Rune paints nothing on a focused menu item, because the
/// library moves focus itself so that a pointer crossing to an open submenu leaves the
/// highlight where it is. The default renderer fills the active item with Rune's focus color.
pub struct MenuItemView<'a, K, G> {
    pub index: usize,
    pub key: &'a K,
    pub label: Cow<'a, str>,
    pub kind: ItemKind<G>,
    /// `None` for an action or a submenu item.
    pub checked: Option<bool>,
    /// The item is the highlighted one of its level: the keyboard or the pointer is on it, or
    /// its submenu is open. At most one per open level.
    pub active: bool,
    /// For a submenu item, whether its submenu is open. `None` for the other kinds.
    pub expanded: Option<bool>,
    pub disabled: bool,
}

pub(crate) type Render<S, K, G> = Rc<dyn for<'a> Fn(&S, &MenuItemView<'a, K, G>) -> El>;
pub(crate) type OnInvoke<S, K, G> = Rc<dyn Fn(&mut S, Invocation<K, G>, &mut Tx)>;

/// A menu button over the items `C` in the app's root state `S`, its state a
/// [`behaviors::Menu`] the app stores. A cheap descriptor: build it where needed.
///
/// The trigger is a `button` with `expanded`. While open, the menu is a modal `menu` named by
/// the trigger, anchored to it and mounted through the [`Layer`], with real focus on the
/// highlighted item, or on the menu itself after a press opened it. The pure machine owns
/// every key: on the trigger Enter, Space and Down open on the first item and Up on the last;
/// in the menu the arrows wrap over every item, disabled ones included, Home, End and
/// typeahead move, Enter and Space activate, Escape closes and Tab closes and moves on. A
/// press outside, the open trigger included, closes and reaches nothing.
///
/// **Submenus.** An [`ItemKind::Submenu`] row opens a nested `menu`, named by the row and
/// placed beside it (to its left under [`Layer::rtl`]), to any depth. Right (Left right to
/// left), Enter and Space open it on its first enabled item. A press opens it, and so does
/// resting the pointer on the row for 100 ms, both with focus staying on the row. Left (Right)
/// and Escape close one level. A pointer that leaves the row for its open submenu and crosses
/// other rows on the way changes nothing while it heads there, and resting 300 ms gives the
/// crossing up. Activating an action at any level closes the whole menu and focus returns to
/// the trigger. Tab at any level closes it and moves on. Row keys are unique across the menu
/// and its submenus.
///
/// At most one menu is open in a window. Menus are modal, and a modal that opens beside
/// another closes it first.
///
/// Checked state lives in the [`behaviors::Menu`]; read it there. `on_invoke` gets each
/// activation once, from any level.
pub struct MenuButton<S, C: MenuCollection + ?Sized> {
    menu: MenuPopup<S, C>,
    trigger: RenderTrigger<S>,
    tooltip: Option<Tooltip<S>>,
}

impl<S: 'static, C> MenuButton<S, C>
where
    C: MenuCollection + ?Sized + 'static,
    C::Key: Display + 'static,
    C::Group: 'static,
{
    /// `scope` keys the trigger and prefixes the menu's and items' keys; unique in the window.
    pub fn new(
        scope: &'static str,
        window: Window<S>,
        lens: Lens<S, C, State<C::Key, C::Group>>,
    ) -> Self {
        MenuButton {
            menu: MenuPopup::new(
                scope,
                window,
                lens,
                Placement::default(),
                ReturnTo::Key(scope),
            ),
            trigger: Rc::new(|_, t| text(t.name.to_owned())),
            tooltip: None,
        }
    }

    /// The kit's trigger (`TriggerView::value` is always `None`). Default: the name as text.
    pub fn trigger(mut self, render: impl Fn(&S, &TriggerView<'_>) -> El + 'static) -> Self {
        self.trigger = Rc::new(render);
        self
    }

    /// The kit's box for the menu and for each submenu; the items go inside it. Default: a
    /// plain column. Give it some area of its own, as for
    /// [`Select::surface`](crate::Select::surface).
    pub fn surface(mut self, render: impl Fn(&S) -> El + 'static) -> Self {
        self.menu.surface = Rc::new(render);
        self
    }

    /// The kit's visuals for one item, at any level. It paints [`MenuItemView::active`].
    /// Default: the label as text, filled with Rune's focus color while active.
    pub fn item(
        mut self,
        render: impl Fn(&S, &MenuItemView<'_, C::Key, C::Group>) -> El + 'static,
    ) -> Self {
        self.menu.render = Some(Rc::new(render));
        self
    }

    /// Where the menu sits against the trigger. A submenu sits beside its row.
    pub fn placement(mut self, placement: Placement) -> Self {
        self.menu.placement = placement;
        self
    }

    /// The menu's motion; see [`Select::transition`](crate::Select::transition).
    pub fn transition(mut self, transition: Transition) -> Self {
        self.menu.transition = Some(transition);
        self
    }

    /// A tooltip for the trigger.
    pub fn tooltip(mut self, tooltip: Tooltip<S>) -> Self {
        self.tooltip = Some(tooltip);
        self
    }

    /// Called once for each item the user activates, at any level, after the menu's own state
    /// changed and before focus returns: focus the callback asks for (a rename field) wins
    /// over the trigger. Not called for the `Set…` inputs, nor for a submenu item.
    pub fn on_invoke(
        mut self,
        invoke: impl Fn(&mut S, Invocation<C::Key, C::Group>, &mut Tx) + 'static,
    ) -> Self {
        self.menu.wiring.invoke = Some(Rc::new(invoke));
        self
    }

    /// The trigger element, to place in the page; while open, the menu goes into `layer`.
    /// `cx` pins `S` to the view's root state.
    pub fn view(&self, s: &S, cx: &Cx<S>, name: &str, layer: &mut Layer<S>) -> El {
        let wiring = &self.menu.wiring;
        let (_, menu) = (wiring.lens.read)(s);
        let keys = wiring.keys;
        let within = layer.within();
        let popup = layer
            .overlays(s)
            .popup(keys.id(), State::<C::Key, C::Group>::policy());
        let view = TriggerView {
            name,
            value: None,
            open: popup.is_open(),
            disabled: menu.disabled(),
        };
        let trigger = popup::trigger(&self.trigger, s, keys, "button", &view);
        let trigger = tooltip::place_trigger(trigger, s, layer, keys, self.tooltip.as_ref());
        if view.open {
            self.menu.push(s, cx, &popup, within, Host::Trigger, layer);
        }
        if view.disabled {
            return trigger;
        }
        let (on_key, on_press) = (wiring.clone(), wiring.clone());
        trigger
            .on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                let Some(press) = keys::press(ev, tx) else {
                    return false;
                };
                on_key.run(s, tx, within, |rows, menu, popup| {
                    menu.on_trigger_key(rows, popup, &press)
                })
            })
            .on_press_tx(move |s: &mut S, tx: &mut Tx| {
                tooltip::hide_and_hold_hover_off(on_press.window, on_press.keys.owner(), s, tx);
                on_press.apply(s, within, Input::Open(Opener::Press), tx)
            })
    }

    /// For a Rune handler of the app's: open, close, set checked state, disable. Carries out
    /// the focus the transition asks for, and calls `on_invoke` only for a user's activation.
    pub fn dispatch(&self, s: &mut S, input: Input<C::Key>, tx: &mut Tx) {
        self.menu.dispatch(s, input, tx)
    }
}

/// What every level of one open menu is built with.
struct Build<'a, S, C: MenuCollection + ?Sized> {
    s: &'a S,
    host: Host<'a>,
    menu: &'a State<C::Key, C::Group>,
    /// Each open row's key, by its element's key.
    row_of: Rc<HashMap<String, C::Key>>,
    within: Within,
    dir: LayoutDirection,
    render: Render<S, C::Key, C::Group>,
    /// The tallest a submenu may be, known once the window has been laid out. Rune bounds an
    /// anchored popup only along the side it opens on, so a long submenu beside its row would
    /// run off the window. Bounded, it scrolls.
    submenu_height: Option<f32>,
}

/// The margin Rune keeps between an anchored popup and the window's edge.
const WINDOW_MARGIN: f32 = 8.0;

/// What opens a menu. It decides what the root level is anchored to and named by, and what a
/// right-click does while the menu is open.
#[derive(Clone, Copy)]
pub(crate) enum Host<'a> {
    /// A menu button: the root is anchored to its trigger and named by it. A right-click
    /// reaches nothing, since the page is inert under the modal.
    Trigger,
    /// A context menu: the root is anchored to its point and named `name`. A right-click
    /// inside `area`, the area's rect when it is laid out, opens the menu afresh there, and
    /// one anywhere else off the menu closes it.
    Area { name: &'a str, area: Option<Rect> },
}

/// An open menu: every open level's surface and items, the pointer observer and the element
/// that answers the menu's timers, all driven through one [`Wiring`].
pub(crate) struct MenuPopup<S, C: MenuCollection + ?Sized> {
    pub(crate) wiring: Wiring<S, C>,
    pub(crate) surface: Rc<dyn Fn(&S) -> El>,
    /// `None` is the default renderer, which needs the view's focus color.
    pub(crate) render: Option<Render<S, C::Key, C::Group>>,
    /// Where the root level sits against what it is anchored to.
    pub(crate) placement: Placement,
    pub(crate) transition: Option<Transition>,
}

impl<S: 'static, C> MenuPopup<S, C>
where
    C: MenuCollection + ?Sized + 'static,
    C::Key: Display + 'static,
    C::Group: 'static,
{
    pub(crate) fn new(
        scope: &'static str,
        window: Window<S>,
        lens: Lens<S, C, State<C::Key, C::Group>>,
        placement: Placement,
        return_to: ReturnTo,
    ) -> Self {
        MenuPopup {
            wiring: Wiring {
                keys: Keys::new(scope),
                window,
                lens,
                invoke: None,
                return_to,
            },
            surface: Rc::new(|_| rune::col()),
            render: None,
            placement,
            transition: None,
        }
    }

    /// Pushes the open menu into `layer`, in the order Rune needs:
    ///
    /// ```text
    /// the root level, a modal
    /// then, inside its trap: each open submenu ─ the pointer observer ─ the timer's answer
    /// ```
    ///
    /// A submenu is positioned only after the row it is anchored to, and it takes presses,
    /// hover and focus only as a member of the modal's trap, so each level mounts after the
    /// one above it. A key heard in a submenu doesn't reach the root's handler, so every
    /// level's surface has its own, which names its [`Level`]. The observer comes after the
    /// last level and covers the window. It sees the pointer in the gaps between levels and
    /// over the page, where a crossing to a submenu is judged, and takes no press or hover.
    pub(crate) fn push(
        &self,
        s: &S,
        cx: &Cx<S>,
        popup: &Popup,
        within: Within,
        host: Host<'_>,
        layer: &mut Layer<S>,
    ) {
        let wiring = &self.wiring;
        let keys = wiring.keys;
        let (rows, menu) = (wiring.lens.read)(s);
        let levels = menu.levels(rows, popup);
        let mut row_of = HashMap::new();
        for (level, i) in levels
            .iter()
            .flat_map(|level| (0..level.rows.len()).map(move |i| (level, i)))
        {
            let (key, row) = (level.rows.key(i), keys.row(&level.rows.key(i)));
            if row_of.insert(row.clone(), key).is_some() {
                layer.fail(LayerError::DuplicateMenuRow {
                    menu: keys.owner(),
                    row,
                });
            }
        }
        let build = Build {
            s,
            host,
            menu,
            row_of: Rc::new(row_of),
            within,
            dir: layer.direction(),
            render: match &self.render {
                Some(render) => render.clone(),
                None => default_render(cx.focus_color()),
            },
            submenu_height: cx
                .layout_size(layer::ROOT)
                .map(|[_, height]| height - 2.0 * WINDOW_MARGIN),
        };
        let mut surfaces = levels.iter().map(|level| self.level(&build, level));
        let Some(root) = surfaces.next() else {
            return;
        };
        let mut inside = layer.nest(
            keys.id(),
            Rc::new(|_: &mut S, _: &KeyEvent, _: &mut Tx| false),
        );
        for submenu in surfaces {
            inside.overlay(submenu);
        }
        inside.overlay(self.observer(host, within));
        let answer = wiring.clone();
        let ticker = layer::ticker(wiring.window, s, keys, move |s: &mut S, tx: &mut Tx| {
            answer.tick(s, tx, within)
        });
        if let Some(ticker) = ticker {
            inside.overlay(ticker);
        }
        let on_dismiss = wiring.clone();
        let modal = popup::modal(
            root,
            wiring.spot(within),
            move |s: &mut S, reason, tx: &mut Tx| {
                on_dismiss.apply(s, within, Input::Close(reason), tx)
            },
        );
        layer.push_modal(modal, inside);
    }

    /// One level's surface with its items. The root is anchored and named as its host says,
    /// and a submenu is anchored to the row that opens it and named by that row. Its
    /// `on_key` hears the keys of that level, and its layout goes to the menu as the target
    /// of a pointer crossing to it.
    fn level(&self, build: &Build<'_, S, C>, open: &OpenLevel<'_, C>) -> El {
        let wiring = &self.wiring;
        let keys = wiring.keys;
        let (within, dir) = (build.within, build.dir);
        let (rows, len) = (open.rows, open.rows.len());
        let items = (0..len).map(|i| {
            let key = rows.key(i);
            let kind = rows.kind(i);
            let active = open.active == Some(i);
            let view = MenuItemView {
                index: i,
                key: &key,
                label: rows.label(i),
                checked: build.menu.checked(rows, i),
                active,
                expanded: (kind == ItemKind::Submenu).then_some(active && open.expanded),
                kind,
                disabled: rows.disabled(i),
            };
            item((build.render)(build.s, &view), &view, len, wiring, within)
        });
        let surface = (self.surface)(build.s);
        let (own, anchor, placement, surface) = match (&open.level, build.host) {
            (Level::Root, Host::Trigger) => (
                keys.popup(),
                keys.owner().to_owned(),
                self.placement,
                surface.labelled_by(keys.owner()),
            ),
            (Level::Root, Host::Area { name, .. }) => (
                keys.popup(),
                keys.point(),
                self.placement,
                surface.label(name),
            ),
            (Level::Sub(trigger), _) => {
                let surface = surface.labelled_by(keys.row(trigger));
                let surface = match build.submenu_height {
                    Some(height) => surface.max_h(height),
                    None => surface,
                };
                (
                    keys.submenu(trigger),
                    keys.row(trigger),
                    BESIDE_ITS_ROW,
                    surface,
                )
            }
        };
        let surface = popup::list_surface(
            surface,
            own.clone(),
            "menu",
            &anchor,
            placement,
            self.transition,
        );
        let (on_key, on_layout) = (wiring.clone(), wiring.clone());
        let (heard_in, laid_out) = (open.level.clone(), open.level.clone());
        let row_of = build.row_of.clone();
        surface
            .children(items)
            .on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                let Some(press) = keys::press(ev, tx) else {
                    return false;
                };
                let focused = tx.focused();
                let observed = if focused == Some(own.as_str()) {
                    Some(None)
                } else {
                    focused
                        .and_then(|element| row_of.get(element))
                        .map(|row| Some(row.clone()))
                };
                on_key.run(s, tx, within, |rows, menu, popup| {
                    if let Some(row) = &observed {
                        menu.observe_focus(rows, popup, &heard_in, row.as_ref());
                    }
                    menu.on_popup_key(rows, popup, &heard_in, &press, PAGE, dir)
                })
            })
            .on_layout_tx(move |s: &mut S, rect: [f32; 4], tx: &mut Tx| {
                let input = Input::LaidOut {
                    level: laid_out.clone(),
                    rect: Rect::from_xywh(rect),
                };
                on_layout.apply(s, within, input, tx);
                tx.live_only();
            })
    }

    /// The full-window observer mounted after the last level. For a context menu it also
    /// hears every right-click, which reaches nothing else while the modal is open. It has
    /// no press or hover handler: with one it would take every press, and none would count
    /// as outside the menu.
    fn observer(&self, host: Host<'_>, within: Within) -> El {
        let (on_move, on_secondary) = (self.wiring.clone(), self.wiring.clone());
        let observer = el()
            .key(self.wiring.keys.pointer())
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .a11y_hidden()
            .transition(Transition::none())
            .on_pointer_move_local(move |s: &mut S, ev, tx: &mut Tx| {
                let at = Point {
                    x: ev.window_x,
                    y: ev.window_y,
                };
                on_move.pointer(s, tx, within, PointerInput::Moved(at));
            });
        let Host::Area { area, .. } = host else {
            return observer;
        };
        observer.on_secondary_press(move |s: &mut S, press, tx: &mut Tx| {
            // A menu that opens afresh at the new point would glide there from the old one.
            tx.instant();
            let at = Point {
                x: press.x,
                y: press.y,
            };
            on_secondary.pointer(s, tx, within, PointerInput::Secondary { at, area });
        })
    }

    pub(crate) fn dispatch(&self, s: &mut S, input: Input<C::Key>, tx: &mut Tx) {
        let within = (self.wiring.window.read)(s)
            .site(self.wiring.keys.owner())
            .map_or(Within::PAGE, |site| site.within);
        self.wiring.apply(s, within, input, tx)
    }
}

fn default_render<S, K, G>(highlight: Color) -> Render<S, K, G> {
    Rc::new(move |_, item: &MenuItemView<'_, K, G>| {
        let label = el().child(text(item.label.to_string()));
        match item.active {
            true => label.fill(highlight),
            false => label,
        }
    })
}

/// One row of any level of any menu. Each pointer move over it and each leave go to the menu,
/// which decides the highlight and moves focus itself, with no ring. A press activates it,
/// and for a submenu row that opens the submenu.
///
/// The row reports moves itself because Rune reports a move to every handler under the
/// pointer before it reports any hover change that move caused. The observer alone would
/// have to decide with the row the pointer was over before the move.
///
/// The order is load-bearing: `El::disabled(true)` also clears focusability, and only a
/// `focusable(true)` after it restores it, so a disabled item still takes focus and reads as
/// disabled.
fn item<S: 'static, C>(
    el: El,
    view: &MenuItemView<'_, C::Key, C::Group>,
    len: usize,
    wiring: &Wiring<S, C>,
    within: Within,
) -> El
where
    C: MenuCollection + ?Sized + 'static,
    C::Key: Display + 'static,
    C::Group: 'static,
{
    let role = match view.kind {
        ItemKind::Action | ItemKind::Submenu => "menuitem",
        ItemKind::Checkbox => "menuitemcheckbox",
        ItemKind::Radio { .. } => "menuitemradio",
    };
    let el = el
        .key(wiring.keys.row(view.key))
        .role(role)
        .label(view.label.to_string())
        .position_in_set(view.index + 1, len);
    let el = match (view.checked, view.expanded) {
        (Some(checked), _) => el.checked(checked),
        (None, Some(expanded)) => el.expanded(expanded),
        (None, None) => el,
    };
    let (on_move, on_leave) = (wiring.clone(), wiring.clone());
    let (moved_over, left) = (view.key.clone(), view.key.clone());
    let el = el
        .disabled(view.disabled)
        .focusable(true)
        .on_pointer_move_local(move |s: &mut S, ev, tx: &mut Tx| {
            let input = PointerInput::Over {
                row: moved_over.clone(),
                at: Point {
                    x: ev.window_x,
                    y: ev.window_y,
                },
            };
            on_move.pointer(s, tx, within, input);
        })
        .on_hover_change(move |s: &mut S, inside: bool, tx: &mut Tx| match inside {
            true => tx.live_only(),
            false => on_leave.pointer(s, tx, within, PointerInput::Left(left.clone())),
        });
    if view.disabled {
        return el;
    }
    let (on_press, key) = (wiring.clone(), view.key.clone());
    el.on_press_tx(move |s: &mut S, tx: &mut Tx| {
        on_press.apply(s, within, Input::Activate(key.clone()), tx)
    })
}

pub(crate) struct Wiring<S, C: MenuCollection + ?Sized> {
    pub(crate) keys: Keys,
    pub(crate) window: Window<S>,
    pub(crate) lens: Lens<S, C, State<C::Key, C::Group>>,
    pub(crate) invoke: Option<OnInvoke<S, C::Key, C::Group>>,
    return_to: ReturnTo,
}

impl<S, C: MenuCollection + ?Sized> Clone for Wiring<S, C> {
    fn clone(&self) -> Self {
        Wiring {
            keys: self.keys,
            window: self.window,
            lens: self.lens,
            invoke: self.invoke.clone(),
            return_to: self.return_to,
        }
    }
}

impl<S: 'static, C> Wiring<S, C>
where
    C: MenuCollection + ?Sized,
    C::Key: Display,
{
    pub(crate) fn apply(&self, s: &mut S, within: Within, input: Input<C::Key>, tx: &mut Tx) {
        self.run(s, tx, within, |rows, menu, popup| {
            menu.apply(rows, popup, input)
        });
    }

    /// A pointer input. Most change nothing the view shows (a move on over the highlighted
    /// row or off the menu, a leave, a move over a row while a crossing holds), and for those
    /// the view doesn't run again.
    fn pointer(&self, s: &mut S, tx: &mut Tx, within: Within, input: PointerInput<C::Key>) {
        let now = tx.clock();
        let changed = self.run(s, tx, within, |rows, menu, popup| {
            menu.pointer(rows, popup, input, now)
        });
        if !changed {
            tx.live_only();
        }
    }

    /// The menu's timer rang. Rune reports the answering element's layout again when it
    /// moves, and a tick with nothing due changes nothing.
    fn tick(&self, s: &mut S, tx: &mut Tx, within: Within) {
        let now = tx.clock();
        let changed = self.run(s, tx, within, |rows, menu, popup| {
            menu.tick(rows, popup, now)
        });
        if !changed {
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

    /// Drives the menu and its popup, then states the menu's next timer to the window, whose
    /// `poll` rings it ([`behaviors::Overlays::tick_at`]).
    fn run<F>(&self, s: &mut S, tx: &mut Tx, within: Within, drive: F) -> bool
    where
        F: FnOnce(&C, &mut State<C::Key, C::Group>, &mut Popup) -> Outcome<C::Key, C::Group>,
    {
        let now = tx.clock();
        let (out, wake) = popup::transact(s, now, self.spot(within), |s, popup| {
            let (rows, menu) = (self.lens.split)(s);
            let out = drive(rows, menu, popup);
            (out, menu.next_wake(popup))
        });
        (self.window.write)(s).tick_at(self.keys.id(), wake, now);
        if let Some(due) = wake {
            tx.wake_at(due);
        }
        self.deliver(s, tx, out)
    }

    fn deliver(&self, s: &mut S, tx: &mut Tx, out: Outcome<C::Key, C::Group>) -> bool {
        let element = |target: &Target<C::Key>| match target {
            Target::Surface => self.keys.popup(),
            Target::Submenu(trigger) => self.keys.submenu(trigger),
            Target::Item(key) => self.keys.row(key),
        };
        for effect in out.effects {
            match effect {
                Effect::Focus { target, visible } => tx.focus(element(&target), visible),
                // A row's key is unique in the window, and the nearest viewport around a row
                // is its own level's surface.
                Effect::Reveal { target } => tx.scroll_into_view(element(&target)),
                _ => {}
            }
        }
        popup::carry_return(
            tx,
            self.return_to,
            State::<C::Key, C::Group>::policy(),
            out.popup,
        );
        if let (Some(invocation), Some(invoke)) = (out.invocation, &self.invoke) {
            invoke(s, invocation, tx);
        }
        out.handled
    }
}
