use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt::Display;
use std::num::NonZeroUsize;
use std::rc::Rc;

use rune::{
    Align, Color, Cx, El, HasPopup, KeyEvent, PointerEvent, Side, Transition, Tx, el, text,
};
use ui_behaviors::menu::{
    Input, Invocation, ItemKind, Level, OpenLevel, Outcome, PointerInput, Target,
};
use ui_behaviors::overlay::Within;
use ui_behaviors::popup::{Opener, Popup};
use ui_behaviors::{Effect, KeyPress, LayoutDirection, Menu as State, MenuCollection, Point, Rect};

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
/// The renderer paints `active`. The default renderer fills the active item with Rune's focus
/// color.
#[non_exhaustive]
pub struct MenuItemView<'a, K, G> {
    /// The item's place in its level, from 0.
    pub index: usize,
    /// The item's key.
    pub key: &'a K,
    /// Its label. The adapter already sets it as the item's accessible name.
    pub label: Cow<'a, str>,
    /// Action, checkbox, radio or submenu, which sets the item's role.
    pub kind: ItemKind<G>,
    /// `None` for an action or a submenu item.
    pub checked: Option<bool>,
    /// The item is the highlighted one of its level: the keyboard or the pointer is on it, or
    /// its submenu is open. At most one per open level.
    pub active: bool,
    /// For a submenu item, whether its submenu is open. `None` for the other kinds.
    pub expanded: Option<bool>,
    /// The item is disabled: it still takes focus, and activating it does nothing.
    pub disabled: bool,
}

pub(crate) type Render<S, K, G> = Rc<dyn for<'a> Fn(&S, &MenuItemView<'a, K, G>) -> El>;
pub(crate) type OnInvoke<S, K, G> = Rc<dyn Fn(&mut S, Invocation<K, G>, &mut Tx)>;

pub(crate) trait Drive<S, K> {
    fn apply(&self, s: &mut S, within: Within, input: Input<K>, tx: &mut Tx);

    fn pointer(&self, s: &mut S, tx: &mut Tx, within: Within, input: PointerInput<K>) -> bool;

    /// A move with no button held at `at`, heard by the item `over` or, with `None`, by an
    /// element around the items.
    fn released(
        &self,
        s: &mut S,
        tx: &mut Tx,
        within: Within,
        at: Point,
        over: Option<&K>,
    ) -> Release {
        let _ = (s, tx, within, at, over);
        Release::NotAwaited
    }

    #[allow(clippy::too_many_arguments)]
    fn key(
        &self,
        s: &mut S,
        tx: &mut Tx,
        within: Within,
        level: &Level<K>,
        focused: Focused<K>,
        press: &KeyPress<'_>,
        dir: LayoutDirection,
    ) -> bool;
}

pub(crate) enum Focused<K> {
    Elsewhere,
    Surface,
    Row(K),
}

impl<K> Focused<K> {
    pub(crate) fn observed(&self) -> Option<Option<&K>> {
        match self {
            Focused::Elsewhere => None,
            Focused::Surface => Some(None),
            Focused::Row(key) => Some(Some(key)),
        }
    }
}

/// What a move with no button held did with a press that awaits its release.
pub(crate) enum Release {
    /// No press awaits one: the move is only a move.
    NotAwaited,
    /// The release ran in this handler, over the item that heard it.
    Ran { changed: bool },
    /// A hit test after this handler finds what the release is over, and the move goes no
    /// further.
    Later,
}

/// Rune reports a release as a move with no button held, wherever the pointer is, to every
/// element under the point that hears moves. While a press awaits its release, an item that
/// hears that move runs the release over itself in its own handler, then takes the move; an
/// element around the items hands the release to a hit test after its handler
/// ([`Release::Later`]).
pub(crate) fn pointer_moved<S, K, D: Drive<S, K> + ?Sized>(
    drive: &D,
    s: &mut S,
    tx: &mut Tx,
    within: Within,
    ev: &PointerEvent,
    input: PointerInput<K>,
) {
    let at = Point::from_f32([ev.window_x, ev.window_y]);
    let over = match &input {
        PointerInput::Over { row, .. } => Some(row),
        _ => None,
    };
    let release = match ev.pressing {
        true => Release::NotAwaited,
        false => drive.released(s, tx, within, at, over),
    };
    let released = match release {
        Release::Later => return,
        Release::Ran { changed } => changed,
        Release::NotAwaited => false,
    };
    if !drive.pointer(s, tx, within, input) && !released {
        tx.live_only();
    }
}

/// The element key of the menu row a picked element is in: [`rune::Picked::data`] finds it from
/// any element inside the row.
pub(crate) struct RowElement(pub(crate) String);

pub(crate) fn pointer_left<S, K, D: Drive<S, K> + ?Sized>(
    drive: &D,
    s: &mut S,
    tx: &mut Tx,
    within: Within,
    row: K,
) {
    if !drive.pointer(s, tx, within, PointerInput::Left(row)) {
        tx.live_only();
    }
}

pub(crate) struct MenuLook<S, K, G> {
    pub(crate) surface: Rc<dyn Fn(&S) -> El>,
    pub(crate) item: ItemRenderer<S, K, G>,
    pub(crate) transition: Option<Transition>,
}

impl<S, K, G> Default for MenuLook<S, K, G> {
    fn default() -> Self {
        MenuLook {
            surface: Rc::new(|_| rune::col()),
            item: ItemRenderer::FilledWithFocusColorWhileActive,
            transition: None,
        }
    }
}

/// A menu button over the items `C` in the app's root state `S`, its state a
/// [`ui_behaviors::Menu`] the app stores. A cheap descriptor: build it where needed.
///
/// The trigger is a `button` with `expanded`. While open, the menu is a modal `menu` named by
/// the trigger, anchored to it and mounted through the [`Layer`], with real focus on the
/// highlighted item, or on the menu itself after a press opened it. The pure machine owns
/// every key: on the trigger Enter, Space and Down open the menu on its first item, a disabled
/// one included, as vercel's does, and Up on its last; in the menu the arrows wrap over every
/// item, disabled ones included, Home, End and typeahead move, Enter and Space activate,
/// Escape closes and Tab closes and moves on. A press outside, the open trigger included,
/// closes and reaches nothing.
///
/// **Submenus.** An [`ItemKind::Submenu`] row opens a nested `menu`, named by the row and
/// placed beside it (to its left under [`Layer::rtl`]), to any depth. On the row, Right (Left
/// right to left), Enter and Space open the submenu on its first enabled item. A press opens
/// it, and so does the pointer once it has come to rest on the row, both with focus staying on
/// the row. A pointer still moving over the row opens nothing. Left (Right) and Escape close
/// one level. A pointer that leaves the row for its open submenu and crosses other rows on the
/// way changes nothing while it heads there, even if it slips off the menus for a moment, and
/// resting gives the crossing up. Activating an action at any level closes the whole menu and
/// focus returns to the trigger. Tab at any level closes it and moves on. Row keys are unique
/// across the menu and its submenus.
///
/// A menu or submenu taller than the window scrolls, under the wheel and as the keyboard
/// moves through it.
///
/// At most one menu is open in a window. Menus are modal, and a modal that opens beside
/// another closes it first.
///
/// Checked state lives in the [`ui_behaviors::Menu`]; read it there. `on_invoke` gets each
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
                ReturnTo::Trigger(scope),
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
        self.menu.look.surface = Rc::new(render);
        self
    }

    /// The kit's visuals for one item, at any level. It paints [`MenuItemView::active`].
    /// Default: the label as text, filled with Rune's focus color while active.
    pub fn item(
        mut self,
        render: impl Fn(&S, &MenuItemView<'_, C::Key, C::Group>) -> El + 'static,
    ) -> Self {
        self.menu.look.item = ItemRenderer::Kit(Rc::new(render));
        self
    }

    /// Where the menu sits against the trigger. A submenu sits beside its row.
    pub fn placement(mut self, placement: Placement) -> Self {
        self.menu.root_placement = placement;
        self
    }

    /// The menu's motion; see [`Select::transition`](crate::Select::transition).
    pub fn transition(mut self, transition: Transition) -> Self {
        self.menu.look.transition = Some(transition);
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
        let trigger = popup::trigger(&self.trigger, s, keys, "button", &view, HasPopup::Menu);
        let trigger = tooltip::place_trigger(trigger, s, layer, keys, self.tooltip.as_ref());
        if view.open {
            self.menu
                .push(s, cx, &popup, within, OpenedFrom::Trigger, layer);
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
                let told = on_key.run(s, tx, within, |rows, menu, popup| {
                    menu.on_trigger_key(rows, popup, &press)
                });
                told.consume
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

struct OpenMenu<'a, S, C: MenuCollection + ?Sized> {
    s: &'a S,
    opened_from: OpenedFrom<'a>,
    root_placement: Placement,
    menu: &'a State<C::Key, C::Group>,
    row_key_by_element: Rc<HashMap<String, C::Key>>,
    within: Within,
    dir: LayoutDirection,
    render: Render<S, C::Key, C::Group>,
    /// Rune bounds an anchored popup only along the side it opens on, so a long submenu
    /// beside its row would run off the window. Bounded, it scrolls.
    submenu_max_height: Option<f32>,
}

/// The margin Rune keeps between an anchored popup and the window's edge.
const WINDOW_MARGIN: f32 = 8.0;

#[derive(Clone, Copy)]
pub(crate) enum OpenedFrom<'a> {
    Trigger,
    Area { name: &'a str, anchor: &'a str },
    Bar,
}

pub(crate) enum ItemRenderer<S, K, G> {
    FilledWithFocusColorWhileActive,
    Kit(Render<S, K, G>),
}

pub(crate) struct MenuPopup<S, C: MenuCollection + ?Sized> {
    pub(crate) wiring: Wiring<S, C>,
    pub(crate) look: MenuLook<S, C::Key, C::Group>,
    pub(crate) root_placement: Placement,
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
        root_placement: Placement,
        return_to: ReturnTo<'static>,
    ) -> Self {
        MenuPopup {
            wiring: Wiring {
                keys: Keys::new(scope),
                window,
                lens,
                invoke: None,
                return_to,
            },
            look: MenuLook::default(),
            root_placement,
        }
    }

    /// A submenu is positioned only after the row it is anchored to, and it takes presses,
    /// hover and focus only as a member of the modal's trap, so each level mounts after the
    /// one above it.
    pub(crate) fn push(
        &self,
        s: &S,
        cx: &Cx<S>,
        popup: &Popup,
        within: Within,
        opened_from: OpenedFrom<'_>,
        layer: &mut Layer<S>,
    ) {
        let wiring = &self.wiring;
        let keys = wiring.keys;
        let (rows, menu) = (wiring.lens.read)(s);
        let levels = menu.levels(rows, popup);
        let drive: Rc<dyn Drive<S, C::Key>> = Rc::new(wiring.clone());
        let surfaces = open_surfaces(
            &self.look,
            drive,
            keys,
            s,
            cx,
            menu,
            &levels,
            within,
            opened_from,
            self.root_placement,
            layer,
        );
        let mut surfaces = surfaces.into_iter();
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

    pub(crate) fn dispatch(&self, s: &mut S, input: Input<C::Key>, tx: &mut Tx) {
        let within = (self.wiring.window.read)(s)
            .site(self.wiring.keys.owner())
            .map_or(Within::PAGE, |site| site.within);
        self.wiring.apply(s, within, input, tx)
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn open_surfaces<S: 'static, C>(
    look: &MenuLook<S, C::Key, C::Group>,
    drive: Rc<dyn Drive<S, C::Key>>,
    keys: Keys,
    s: &S,
    cx: &Cx<S>,
    menu: &State<C::Key, C::Group>,
    levels: &[OpenLevel<'_, C>],
    within: Within,
    opened_from: OpenedFrom<'_>,
    root_placement: Placement,
    layer: &mut Layer<S>,
) -> Vec<El>
where
    C: MenuCollection + ?Sized + 'static,
    C::Key: Display + 'static,
    C::Group: 'static,
{
    let mut row_key_by_element = HashMap::new();
    for (level, i) in levels
        .iter()
        .flat_map(|level| (0..level.rows.len()).map(move |i| (level, i)))
    {
        let (key, row) = (level.rows.key(i), keys.row(&level.rows.key(i)));
        if row_key_by_element.insert(row.clone(), key).is_some() {
            layer.fail(LayerError::DuplicateMenuRow {
                menu: keys.owner(),
                row,
            });
        }
    }
    let open = OpenMenu {
        s,
        opened_from,
        root_placement,
        menu,
        row_key_by_element: Rc::new(row_key_by_element),
        within,
        dir: layer.direction(),
        render: match &look.item {
            ItemRenderer::Kit(render) => render.clone(),
            ItemRenderer::FilledWithFocusColorWhileActive => filled_with(cx.focus_color()),
        },
        submenu_max_height: cx
            .layout_size(layer::WINDOW_FILLING_ROOT)
            .map(|[_, height]| height - 2.0 * WINDOW_MARGIN),
    };
    levels
        .iter()
        .enumerate()
        .map(|(depth, level)| surface(look, &drive, keys, &open, level, depth))
        .collect()
}

fn surface<S: 'static, C>(
    look: &MenuLook<S, C::Key, C::Group>,
    drive: &Rc<dyn Drive<S, C::Key>>,
    keys: Keys,
    menu: &OpenMenu<'_, S, C>,
    open: &OpenLevel<'_, C>,
    depth: usize,
) -> El
where
    C: MenuCollection + ?Sized + 'static,
    C::Key: Display + 'static,
    C::Group: 'static,
{
    let (within, dir) = (menu.within, menu.dir);
    let (rows, len) = (open.rows, open.rows.len());
    let items = (0..len).map(|i| {
        let key = rows.key(i);
        let kind = rows.kind(i);
        let active = open.active == Some(i);
        let view = MenuItemView {
            index: i,
            key: &key,
            label: rows.label(i),
            checked: menu.menu.checked(rows, i),
            active,
            expanded: (kind == ItemKind::Submenu).then_some(active && open.expanded),
            kind,
            disabled: rows.disabled(i),
        };
        item::<S, C>(
            (menu.render)(menu.s, &view),
            &view,
            len,
            drive,
            keys,
            within,
        )
    });
    let surface = (look.surface)(menu.s);
    let (own, anchor, placement, surface) = match (&open.level, menu.opened_from) {
        (Level::Sub(trigger), opened_from) => {
            let surface = surface.labelled_by(keys.row(trigger));
            let surface = match menu.submenu_max_height {
                Some(height) => surface.max_h(height),
                None => surface,
            };
            let placement = match opened_from {
                OpenedFrom::Bar if depth == 0 => menu.root_placement,
                _ => BESIDE_ITS_ROW,
            };
            (keys.submenu(trigger), keys.row(trigger), placement, surface)
        }
        (Level::Root, OpenedFrom::Area { name, anchor }) => (
            keys.popup(),
            anchor.to_owned(),
            menu.root_placement,
            surface.label(name),
        ),
        (Level::Root, OpenedFrom::Trigger | OpenedFrom::Bar) => (
            keys.popup(),
            keys.owner().to_owned(),
            menu.root_placement,
            surface.labelled_by(keys.owner()),
        ),
    };
    let surface = popup::list_surface(
        surface,
        own.clone(),
        "menu",
        &anchor,
        placement,
        look.transition,
    );
    let (on_key, on_layout, on_move) = (drive.clone(), drive.clone(), drive.clone());
    let (heard_in, laid_out) = (open.level.clone(), open.level.clone());
    let row_key_by_element = menu.row_key_by_element.clone();
    surface
        .children(items)
        .on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
            let Some(press) = keys::press(ev, tx) else {
                return false;
            };
            let focused = match tx.focused() {
                Some(element) if element == own => Focused::Surface,
                Some(element) => match row_key_by_element.get(element) {
                    Some(row) => Focused::Row(row.clone()),
                    None => Focused::Elsewhere,
                },
                None => Focused::Elsewhere,
            };
            on_key.key(s, tx, within, &heard_in, focused, &press, dir)
        })
        .on_layout_tx(move |s: &mut S, rect: [f32; 4], tx: &mut Tx| {
            let input = Input::LaidOut {
                level: laid_out.clone(),
                rect: Rect::from_xywh_f32(rect),
            };
            on_layout.apply(s, within, input, tx);
            tx.live_only();
        })
        .on_pointer_move_local(move |s: &mut S, ev, tx: &mut Tx| {
            let at = Point::from_f32([ev.window_x, ev.window_y]);
            pointer_moved(&*on_move, s, tx, within, &ev, PointerInput::Moved(at));
        })
}

fn filled_with<S, K, G>(highlight: Color) -> Render<S, K, G> {
    Rc::new(move |_, item: &MenuItemView<'_, K, G>| {
        let label = el().child(text(item.label.to_string()));
        match item.active {
            true => label.fill(highlight),
            false => label,
        }
    })
}

///
/// A disabled item is `aria_disabled`, not `disabled`: Rune's `El::disabled` takes an element
/// out of focus whatever comes after it, and a disabled item still takes focus and reads as
/// disabled.
fn item<S: 'static, C>(
    el: El,
    view: &MenuItemView<'_, C::Key, C::Group>,
    len: usize,
    drive: &Rc<dyn Drive<S, C::Key>>,
    keys: Keys,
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
        .key(keys.row(view.key))
        .role(role)
        .label(view.label.to_string())
        .position_in_set(view.index + 1, len);
    let el = match (view.checked, view.expanded) {
        (Some(checked), _) => el.checked(checked),
        // Rune lays a submenu out beside the menu, not inside its row, so the row owns it.
        (None, Some(expanded)) => el
            .expanded(expanded)
            .has_popup(HasPopup::Menu)
            .owns(keys.submenu(view.key)),
        (None, None) => el,
    };
    let (on_move, on_leave) = (drive.clone(), drive.clone());
    let (moved_over, left) = (view.key.clone(), view.key.clone());
    let el = el
        // A disabled item still takes focus (APG), so it's only `aria_disabled`.
        .focusable(true)
        .aria_disabled(view.disabled)
        .data(RowElement(keys.row(view.key)))
        .on_pointer_move_local(move |s: &mut S, ev, tx: &mut Tx| {
            let input = PointerInput::Over {
                row: moved_over.clone(),
                at: Point::from_f32([ev.window_x, ev.window_y]),
            };
            pointer_moved(&*on_move, s, tx, within, &ev, input);
        })
        .on_hover_change(move |s: &mut S, inside: bool, tx: &mut Tx| match inside {
            true => tx.live_only(),
            false => pointer_left(&*on_leave, s, tx, within, left.clone()),
        });
    if view.disabled {
        return el;
    }
    let (on_press, key) = (drive.clone(), view.key.clone());
    el.on_press_tx(move |s: &mut S, tx: &mut Tx| {
        on_press.apply(s, within, Input::Activate(key.clone()), tx)
    })
}

struct Told {
    consume: bool,
    changed: bool,
}

impl<S: 'static, C> Drive<S, C::Key> for Wiring<S, C>
where
    C: MenuCollection + ?Sized,
    C::Key: Display,
{
    fn apply(&self, s: &mut S, within: Within, input: Input<C::Key>, tx: &mut Tx) {
        Wiring::apply(self, s, within, input, tx)
    }

    fn pointer(&self, s: &mut S, tx: &mut Tx, within: Within, input: PointerInput<C::Key>) -> bool {
        let now = tx.clock();
        let told = self.run(s, tx, within, |rows, menu, popup| {
            menu.pointer(rows, popup, input, now)
        });
        told.changed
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
        let told = self.run(s, tx, within, |rows, menu, popup| {
            if let Some(row) = focused.observed() {
                menu.observe_focus(rows, popup, level, row);
            }
            menu.on_popup_key(rows, popup, level, press, PAGE, dir)
        });
        told.consume
    }
}

pub(crate) struct Wiring<S, C: MenuCollection + ?Sized> {
    pub(crate) keys: Keys,
    pub(crate) window: Window<S>,
    pub(crate) lens: Lens<S, C, State<C::Key, C::Group>>,
    pub(crate) invoke: Option<OnInvoke<S, C::Key, C::Group>>,
    return_to: ReturnTo<'static>,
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

    fn tick(&self, s: &mut S, tx: &mut Tx, within: Within) {
        let now = tx.clock();
        let told = self.run(s, tx, within, |rows, menu, popup| {
            menu.tick(rows, popup, now)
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

    fn deliver(&self, s: &mut S, tx: &mut Tx, out: Outcome<C::Key, C::Group>) -> Told {
        let element = |target: &Target<C::Key>| match target {
            Target::Surface => self.keys.popup(),
            Target::Submenu(trigger) => self.keys.submenu(trigger),
            Target::Item(key) => self.keys.row(key),
        };
        for effect in out.effects {
            match effect {
                Effect::Focus { target, visible } => tx.focus(element(&target), visible),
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
        Told {
            consume: out.consume,
            changed: out.changed,
        }
    }
}
