use std::rc::Rc;

use rune::{Align, Current, Cx, El, Key, KeyEvent, Side, Transition, Tx, col, el, row, text};
use ui_behaviors::navigation_menu::{
    Bar, BarItem, BarKey, ItemKind, NavPointer, NavigationMenuPolicy, bar_key, panel_key,
    step_index,
};
use ui_behaviors::overlay::{Overlays, PopupId, Within};
use ui_behaviors::popup::{CloseReason, Input, Opener, OpeningKey, PopupKind, PopupPolicy};
use ui_behaviors::{LayoutDirection, Orientation, Point, Rect};

use crate::keys::{self, Keys};
use crate::layer::{self, EscapeAt, Layer, OnKey, Window};
use crate::popup::{self, Placement, ReturnTo, Spot};

/// One top-level item or panel link, for the kit's renderers. The kit returns the item's
/// visuals, and the adapter adds the key, role, name, expanded state, focus and handlers.
#[non_exhaustive]
pub struct NavItemView<'a> {
    /// The item's key, as the app gave it.
    pub key: &'static str,
    /// Its name. The adapter sets it as the accessible name.
    pub label: &'a str,
    /// A trigger whose panel shows now.
    pub open: bool,
    /// A trigger that opens nothing and takes no focus.
    pub disabled: bool,
    /// A link to the page the app shows now. The adapter tells a screen reader so, and the kit
    /// draws it.
    pub current: bool,
    /// The bar's orientation.
    pub orientation: Orientation,
}

type Render<S> = Rc<dyn for<'a> Fn(&S, &NavItemView<'a>) -> El>;
type RenderList<S> = Rc<dyn Fn(&S, Orientation) -> El>;
type Follow<S> = Rc<dyn Fn(&mut S, &'static str, &mut Tx)>;
type Content<'a, S> = Box<dyn FnOnce(&S, &mut Cx<S>, &mut NavPanel<'_, S>) -> El + 'a>;

/// A trigger of the bar, a button that opens and closes its panel. Its content closure builds
/// the panel's content while the panel shows.
pub struct NavTrigger<'a, S> {
    key: &'static str,
    label: &'a str,
    disabled: bool,
    hidden: bool,
    content: Content<'a, S>,
}

impl<'a, S> NavTrigger<'a, S> {
    /// The trigger keyed `key`, one key path segment unique in the window, named `label`. While
    /// its panel shows, `content` builds what goes in it, with the panel's own level.
    pub fn new(
        key: &'static str,
        label: &'a str,
        content: impl FnOnce(&S, &mut Cx<S>, &mut NavPanel<'_, S>) -> El + 'a,
    ) -> Self {
        NavTrigger {
            key,
            label,
            disabled: false,
            hidden: false,
            content: Box::new(content),
        }
    }

    /// `true` makes it open nothing and take no focus, and the arrows pass over it. An open
    /// panel of it closes. Default: `false`.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// `true` leaves it out of the bar, as a bar too narrow for every item does, and the
    /// arrows pass over it. Default: `false`.
    pub fn hidden(mut self, hidden: bool) -> Self {
        self.hidden = hidden;
        self
    }
}

/// A link of the bar or of a panel, straight to a page. A press, Return or an assistive Click
/// follows it ([`NavigationMenu::on_follow`]) and closes the open panels.
pub struct NavLink<'a> {
    key: &'static str,
    label: &'a str,
    current: bool,
    close_on_select: Option<bool>,
    hidden: bool,
}

impl<'a> NavLink<'a> {
    /// The link keyed `key` and named `label`. In the bar its key is the element's key, unique
    /// in the window. In a panel the panel's [`Layer::key`] keys it.
    pub fn new(key: &'static str, label: &'a str) -> Self {
        NavLink {
            key,
            label,
            current: false,
            close_on_select: None,
            hidden: false,
        }
    }

    /// `true` for the link to the page the app shows now, which a screen reader hears as the
    /// current page (`aria-current="page"`) and the kit draws ([`NavItemView::current`]). Mark
    /// one link at most. Taken from the page the app shows in each view, it moves with the page,
    /// while a panel shows too. Default: `false`.
    pub fn current(mut self, current: bool) -> Self {
        self.current = current;
        self
    }

    /// Whether following it closes the open panels. Overrides the menu's
    /// [`NavigationMenu::close_on_select`].
    pub fn close_on_select(mut self, close: bool) -> Self {
        self.close_on_select = Some(close);
        self
    }

    /// `true` leaves it out of the bar, and the arrows pass over it. Default: `false`.
    pub fn hidden(mut self, hidden: bool) -> Self {
        self.hidden = hidden;
        self
    }
}

/// One top-level item of the bar, in [`NavigationMenu::view`]'s order.
pub enum NavItem<'a, S> {
    /// A trigger and its panel.
    Trigger(NavTrigger<'a, S>),
    /// A link.
    Link(NavLink<'a>),
}

impl<'a, S> From<NavTrigger<'a, S>> for NavItem<'a, S> {
    fn from(trigger: NavTrigger<'a, S>) -> Self {
        NavItem::Trigger(trigger)
    }
}

impl<'a, S> From<NavLink<'a>> for NavItem<'a, S> {
    fn from(link: NavLink<'a>) -> Self {
        NavItem::Link(link)
    }
}

/// An open panel's content while the trigger's content closure builds it.
pub struct NavPanel<'l, S> {
    layer: &'l mut Layer<S>,
    links: Vec<String>,
    wiring: Rc<Wiring<S>>,
}

impl<S: 'static> NavPanel<'_, S> {
    /// The panel's level, for what the content builds that opens a popup, such as a popover or
    /// a navigation menu nested in this one.
    pub fn layer(&mut self) -> &mut Layer<S> {
        self.layer
    }

    /// A link of the panel, keyed by the panel's [`Layer::key`]. Down and the arrow toward the
    /// inline end move focus to the next of the panel's links, Up and the other one to the
    /// previous, Home and End to the first and last, in the order the content builds them.
    pub fn link(&mut self, s: &S, link: NavLink<'_>) -> El {
        let element = self.layer.key(link.key);
        self.links.push(element.clone());
        self.wiring.link(s, &link, element)
    }
}

/// A navigation menu, a site's navigation as a bar of links and triggers, where each trigger
/// shows a panel of links, as the WAI-ARIA disclosure navigation menu has it. A cheap
/// descriptor, which the module docs of [`ui_behaviors::navigation_menu`] describe in full.
///
/// - The bar is a `navigation` landmark named by [`NavigationMenu::view`]'s name, holding a
///   `list` of `listitem`s. A menu built in another menu's panel, or in a popup open in one, is
///   nested. It is a plain element with no landmark of its own.
/// - Each trigger is a `button` that says whether its panel is expanded and, while it shows,
///   controls it. Every trigger and link is a Tab stop.
/// - The pointer resting on a trigger opens its panel after the menu's delay (50 ms), and the
///   pointer leaving the triggers and the panel closes a panel it opened after the close delay
///   (50 ms). The pointer moving to another trigger switches to its panel at once, unless it
///   crosses the trigger on its way down to the panel.
/// - A press, Space or Return on a trigger toggles its panel. A press on a trigger the pointer
///   opened keeps it open.
/// - The arrows along the bar move between its items, Home and End to the ends, without
///   wrapping. Down on a trigger, or the arrow toward the inline end on a vertical bar, opens
///   its panel and moves into it. In a panel, the arrows move between its links.
/// - The open panel sits in its trigger's list item, right after the trigger, so Tab is Rune's
///   own: Tab from an open trigger moves into its panel and past its last stop on to the next
///   item, and Shift-Tab from the stop after the trigger, in the bar or past it, back into the
///   panel's last stop.
/// - Escape anywhere in the menu closes the panel and gives focus back to its trigger. Focus
///   moving anywhere outside the bar and the panel, and a press outside them, close it. The
///   window losing focus leaves it open.
/// - Following a link closes the open panel, and every menu it is nested in, through any popup
///   between them.
///
/// The panel opens below a horizontal bar, lined up with the trigger's start, and beside a
/// vertical one. It is a keyed surface with no role, which Rune reads as an unnamed `group`, in
/// the trigger's list item, so a screen reader reads its links in the item, as the APG example
/// has them. It is raised (`El::raise`), so it draws above the page and takes the pointer first.
/// The [`Layer`] mounts every popup raised after the page, so a popup open in the panel or
/// anywhere else draws above it and takes the pointer first where they overlap, and a modal
/// dialog takes every press. A clip on the bar or on an element around it clips the panel too.
/// The surface holds the content in a column that fills it (`El::w_full`, `El::h_full`), so
/// content that grows (`El::grow`) fills the surface, and a scroll viewport in it (`.shrink()`
/// and `.min_h(0.0)`) scrolls when the window is too short for the surface.
///
/// The library sets each trigger's key, role, name, expanded state, `controls`, `focusable`,
/// `on_press`, `on_key`, `on_pointer_move_local`, `on_hover_change` and focus-within
/// callback. It sets each link's key, role, name, `focusable`, `press_on_return`,
/// `on_press` and focus-within callback, the current page's link's `current`, and a bar
/// link's `on_key`. It sets the panel surface's key, placement, `raise`, `focusable`,
/// `tab_index`, `focus_return`, `on_key`, `on_hover_change`, `on_layout_tx`, focus-within
/// callback and `on_any_press`. The kit's renderers set none of those.
///
/// Where this differs from vercel's:
///
/// - Rune's press handler gets no modifier keys, so a press that would open a link elsewhere
///   follows it and closes the panels too.
/// - In a panel the arrows move only between the links built with [`NavPanel::link`]. vercel's
///   move between every Tab stop of the panel.
/// - When the panel's last control leaves or turns disabled while it has focus, focus goes to the
///   panel's trigger, and the panel stays open. vercel's panel takes focus itself.
pub struct NavigationMenu<S> {
    menu: &'static str,
    window: Window<S>,
    orientation: Orientation,
    policy: NavigationMenuPolicy,
    close_on_select: bool,
    list: RenderList<S>,
    trigger: Render<S>,
    link: Render<S>,
    surface: Rc<dyn Fn(&S) -> El>,
    placement: Option<Placement>,
    transition: Option<Transition>,
    follow: Option<Follow<S>>,
}

impl<S: 'static> NavigationMenu<S> {
    /// The menu named `menu`, one key path segment unique in the window, which keys its bar.
    /// Its state lives in `window`.
    pub fn new(menu: &'static str, window: Window<S>) -> Self {
        let label: Render<S> = Rc::new(|_, item| text(item.label.to_owned()));
        NavigationMenu {
            menu: Keys::new(menu).owner(),
            window,
            orientation: Orientation::Horizontal,
            policy: NavigationMenuPolicy::default(),
            close_on_select: true,
            list: Rc::new(|_, orientation| match orientation {
                Orientation::Horizontal => row(),
                Orientation::Vertical => col(),
            }),
            trigger: label.clone(),
            link: label,
            surface: Rc::new(|_| col()),
            placement: None,
            transition: None,
            follow: None,
        }
    }

    /// Which arrows move along the bar, and where the panels open, below a horizontal bar and
    /// beside a vertical one. Default: horizontal.
    pub fn orientation(mut self, orientation: Orientation) -> Self {
        self.orientation = orientation;
        self
    }

    /// The open and close delays, and whether the pointer opens panels. Default:
    /// [`NavigationMenuPolicy::default`], vercel's.
    pub fn policy(mut self, policy: NavigationMenuPolicy) -> Self {
        self.policy = policy;
        self
    }

    /// Whether following a link closes the open panels. A link's own
    /// [`NavLink::close_on_select`] wins. Default: `true`.
    pub fn close_on_select(mut self, close: bool) -> Self {
        self.close_on_select = close;
        self
    }

    /// Called with a link's key when the user follows it with a press, Return or an assistive
    /// Click. The app shows the page.
    pub fn on_follow(mut self, follow: impl Fn(&mut S, &'static str, &mut Tx) + 'static) -> Self {
        self.follow = Some(Rc::new(follow));
        self
    }

    /// The kit's bar box. The items go inside it in order. Default: a row, a column for a
    /// vertical bar.
    pub fn list(mut self, render: impl Fn(&S, Orientation) -> El + 'static) -> Self {
        self.list = Rc::new(render);
        self
    }

    /// The kit's visuals for a trigger. Default: its label as text.
    pub fn trigger(mut self, render: impl Fn(&S, &NavItemView<'_>) -> El + 'static) -> Self {
        self.trigger = Rc::new(render);
        self
    }

    /// The kit's visuals for a link, in the bar or in a panel. Default: its label as text.
    pub fn link(mut self, render: impl Fn(&S, &NavItemView<'_>) -> El + 'static) -> Self {
        self.link = Rc::new(render);
        self
    }

    /// The kit's panel box. The content goes inside it.
    pub fn surface(mut self, render: impl Fn(&S) -> El + 'static) -> Self {
        self.surface = Rc::new(render);
        self
    }

    /// Where a panel sits against its trigger. Default: below a horizontal bar, lined up with
    /// the trigger's start, and beside a vertical one at its inline end, 4 points away, as
    /// vercel's.
    pub fn placement(mut self, placement: Placement) -> Self {
        self.placement = Some(placement);
        self
    }

    /// The panel's motion as it opens and closes; see
    /// [`Select::transition`](crate::Select::transition). A switch closes one panel and opens
    /// the next.
    pub fn transition(mut self, transition: Transition) -> Self {
        self.transition = Some(transition);
        self
    }

    /// The bar named `name`, holding `items` in order, to place in `layer`'s level. While a
    /// trigger's panel shows it goes into `layer`, its content built by the trigger's content
    /// closure with the panel's own level.
    pub fn view<'a>(
        &self,
        s: &S,
        cx: &mut Cx<S>,
        layer: &mut Layer<S>,
        name: &str,
        items: impl IntoIterator<Item = NavItem<'a, S>>,
    ) -> El {
        let items: Vec<NavItem<'a, S>> = items.into_iter().collect();
        let within = layer.within();
        let bar = Bar {
            menu: self.menu,
            items: items.iter().map(bar_item).collect(),
            orientation: self.orientation,
            policy: self.policy,
        };
        let overlays = layer.overlays(s);
        let open = overlays.navigation_menu(self.menu);
        let nested = !panels_around(overlays, within).is_empty();
        let wiring = Rc::new(Wiring {
            menu: self.menu,
            window: self.window,
            bar: bar.clone(),
            dir: layer.direction(),
            within,
            close_on_select: self.close_on_select,
            follow: self.follow.clone(),
            render_link: self.link.clone(),
        });
        layer.nav_bar(bar);
        let mut list = (self.list)(s, self.orientation).role("list");
        for item in items {
            let parts = match item {
                NavItem::Trigger(trigger) if !trigger.hidden => {
                    let shows = open == Some(trigger.key);
                    let button = self.trigger_element(s, &trigger, shows, &wiring);
                    match shows {
                        true => vec![button, self.panel(s, cx, layer, trigger, &wiring)],
                        false => vec![button],
                    }
                }
                NavItem::Link(link) if !link.hidden => {
                    let element = link.key.to_owned();
                    let key = link.key;
                    let on_key = wiring.clone();
                    vec![(wiring.link(s, &link, element)).on_key(
                        move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                            on_key.item_key(s, key, ev, tx)
                        },
                    )]
                }
                NavItem::Trigger(_) | NavItem::Link(_) => continue,
            };
            list = list.child(el().role("listitem").children(parts));
        }
        let root = el().key(self.menu).child(list);
        let root = match nested {
            true => root,
            false => root.role("navigation").label(name),
        };
        match open {
            Some(open) => layer::press_zone(root, PopupId(open), within),
            None => root,
        }
    }

    /// For a Rune handler of the app's. Opens the panel of `trigger`, a trigger the last frame
    /// built with [`NavigationMenu::view`], switching from another panel of the menu at once.
    /// Focus stays where it is. A panel the pointer opened stays, and the pointer no longer
    /// closes it.
    pub fn open(&self, s: &mut S, trigger: &'static str, tx: &mut Tx) {
        let overlays = (self.window.write)(s);
        overlays.open_navigation(trigger, Opener::Programmatic, tx.clock());
        wake(overlays, tx);
    }

    /// For a Rune handler of the app's. Closes the menu's open panel (`Programmatic`). Focus in
    /// it goes back to its trigger. Focus anywhere else stays.
    pub fn close(&self, s: &mut S, tx: &mut Tx) {
        let Some(trigger) = (self.window.read)(s).navigation_menu(self.menu) else {
            return;
        };
        close_panel(self.window, s, trigger, CloseReason::Programmatic, tx);
    }

    fn trigger_element(
        &self,
        s: &S,
        trigger: &NavTrigger<'_, S>,
        open: bool,
        wiring: &Rc<Wiring<S>>,
    ) -> El {
        let key = trigger.key;
        let view = NavItemView {
            key,
            label: trigger.label,
            open,
            disabled: trigger.disabled,
            current: false,
            orientation: self.orientation,
        };
        let button = (self.trigger)(s, &view)
            .key(key)
            .role("button")
            .label(trigger.label)
            .expanded(open)
            .controls(Keys::new(key).popup())
            .focusable(true)
            // `El::disabled` also takes the trigger out of the Tab order.
            .disabled(trigger.disabled);
        if trigger.disabled {
            return button;
        }
        let (on_press, on_key) = (wiring.clone(), wiring.clone());
        let (on_move, on_hover) = (wiring.clone(), wiring.clone());
        let button = button
            .on_press(move |s: &mut S, tx: &mut Tx| {
                let by = match tx.by_keys() {
                    true => Opener::Keyboard(OpeningKey::Space),
                    false => Opener::Press,
                };
                on_press.press(s, key, by, tx)
            })
            .on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| on_key.trigger_key(s, key, ev, tx))
            .on_pointer_move_local(move |s: &mut S, ev, tx: &mut Tx| {
                let at = Point::from_f32([ev.window_x, ev.window_y]);
                on_move.pointer(s, NavPointer::Over { item: key, at }, tx)
            })
            .on_hover_change(move |s: &mut S, inside: bool, tx: &mut Tx| match inside {
                true => tx.live_only(),
                false => on_hover.pointer(s, NavPointer::Left { item: key }, tx),
            });
        layer::polls_when_focus_moves(button)
    }

    fn panel<'a>(
        &self,
        s: &S,
        cx: &mut Cx<S>,
        layer: &mut Layer<S>,
        trigger: NavTrigger<'a, S>,
        wiring: &Rc<Wiring<S>>,
    ) -> El {
        let key = trigger.key;
        let keys = Keys::new(key);
        let (id, within) = (keys.id(), wiring.within);
        let links = Rc::new(std::cell::RefCell::new(Vec::new()));
        let on_key = wiring.clone().panel_key(key, links.clone());
        let mut inner = layer.nest(id, on_key.clone());
        let mut panel = NavPanel {
            layer: &mut inner,
            links: Vec::new(),
            wiring: wiring.clone(),
        };
        let body = (trigger.content)(s, cx, &mut panel);
        *links.borrow_mut() = panel.links;
        let Placement { side, align, gap } = self.placement.unwrap_or_else(|| self.placed());
        let (on_hover, on_layout) = (wiring.clone(), wiring.clone());
        let stops = col().key(stops(keys)).role("presentation");
        let stops = stops.w_full().h_full().child(body);
        let surface = (self.surface)(s)
            .key(keys.popup())
            .focusable(true)
            .tab_index(-1)
            .anchored_fit(key, side, align, gap)
            .raise()
            .focus_return(key)
            .on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| on_key(s, ev, tx))
            .on_hover_change(move |s: &mut S, inside: bool, tx: &mut Tx| {
                on_hover.pointer(s, NavPointer::Panel(inside), tx)
            })
            .on_layout_tx(move |s: &mut S, rect: [f32; 4], tx: &mut Tx| {
                on_layout.pointer(s, NavPointer::PanelAt(Rect::from_xywh_f32(rect)), tx)
            })
            .child(stops);
        let surface = layer::polls_when_focus_moves(surface);
        let surface = layer::press_zone(surface, id, within);
        let surface = layer::sees_presses(surface, self.window, id);
        layer.adopt(inner);
        match self.transition {
            Some(transition) => surface.transition(transition),
            None => surface,
        }
    }

    /// Rune mirrors an anchor's side and alignment right to left, so the start is the
    /// trigger's right edge there and `Side::Right` its left.
    fn placed(&self) -> Placement {
        let side = match self.orientation {
            Orientation::Horizontal => Side::Bottom,
            Orientation::Vertical => Side::Right,
        };
        Placement {
            side,
            align: Align::Start,
            gap: 4.0,
        }
    }
}

fn bar_item<S>(item: &NavItem<'_, S>) -> BarItem {
    match item {
        NavItem::Trigger(trigger) => BarItem {
            key: trigger.key,
            kind: ItemKind::Trigger {
                disabled: trigger.disabled,
            },
            hidden: trigger.hidden,
        },
        NavItem::Link(link) => BarItem {
            key: link.key,
            kind: ItemKind::Link,
            hidden: link.hidden,
        },
    }
}

/// The triggers of the navigation panels that level `within` sits in, innermost first,
/// through any popup between them.
fn panels_around(overlays: &Overlays, within: Within) -> Vec<&'static str> {
    let mut panels = Vec::new();
    let mut level = within;
    while let Some(PopupId(parent)) = level.parent() {
        if overlays.navigation_menu_of(parent).is_some() {
            panels.push(parent);
        }
        let opened = overlays.opened().find(|(id, _)| id.0 == parent);
        level = opened.map_or(Within::PAGE, |(_, within)| within);
    }
    panels
}

/// The box around a panel's content, which Down focuses: Rune focuses the first focusable
/// element in it, and nothing when it has none. Its role leaves it out of the accessibility tree.
/// A column that fills the surface, as [`NavigationMenu`] promises.
fn stops(keys: Keys) -> String {
    keys.part("ui-behaviors/stops")
}

fn wake(overlays: &Overlays, tx: &mut Tx) {
    if let Some(due) = overlays.next_wake() {
        tx.wake_at(due);
    }
}

fn spot<S>(window: Window<S>, trigger: &'static str) -> Spot<S> {
    Spot {
        window,
        id: PopupId(trigger),
        policy: PopupPolicy::preset(PopupKind::NavigationMenu),
        within: Within::PAGE,
    }
}

fn close_panel<S: 'static>(
    window: Window<S>,
    s: &mut S,
    trigger: &'static str,
    reason: CloseReason,
    tx: &mut Tx,
) {
    let spot = spot(window, trigger);
    let close = Input::Close(reason);
    let change = popup::transact(s, tx.clock(), spot, |_, popup| popup.apply(close));
    popup::carry_return(tx, ReturnTo::Trigger(trigger), spot.policy, change);
}

struct Wiring<S> {
    menu: &'static str,
    window: Window<S>,
    bar: Bar,
    dir: LayoutDirection,
    within: Within,
    close_on_select: bool,
    follow: Option<Follow<S>>,
    render_link: Render<S>,
}

impl<S: 'static> Wiring<S> {
    fn link(self: &Rc<Self>, s: &S, link: &NavLink<'_>, element: String) -> El {
        let view = NavItemView {
            key: link.key,
            label: link.label,
            open: false,
            disabled: false,
            current: link.current,
            orientation: self.bar.orientation,
        };
        let (key, close) = (
            link.key,
            link.close_on_select.unwrap_or(self.close_on_select),
        );
        let on_press = self.clone();
        let link = (self.render_link)(s, &view)
            .key(element)
            .role("link")
            .label(link.label)
            .focusable(true)
            .press_on_return()
            .on_press(move |s: &mut S, tx: &mut Tx| on_press.follow(s, key, close, tx));
        let link = match view.current {
            true => link.current(Current::Page),
            false => link,
        };
        layer::polls_when_focus_moves(link)
    }

    fn pointer(&self, s: &mut S, input: NavPointer, tx: &mut Tx) {
        let overlays = (self.window.write)(s);
        let changed = overlays.navigation_pointer(self.menu, input, tx.clock());
        wake(overlays, tx);
        if !changed {
            tx.live_only();
        }
    }

    fn press(&self, s: &mut S, trigger: &'static str, by: Opener, tx: &mut Tx) {
        let overlays = (self.window.write)(s);
        let change = overlays.press_navigation(trigger, by, tx.clock());
        wake(overlays, tx);
        let policy = spot(self.window, trigger).policy;
        popup::carry_return(tx, ReturnTo::Trigger(trigger), policy, change);
    }

    fn follow(&self, s: &mut S, link: &'static str, close: bool, tx: &mut Tx) {
        if let Some(follow) = &self.follow {
            follow(s, link, tx);
        }
        if close {
            self.close_with_enclosing_menus(s, tx);
        }
    }

    fn close_with_enclosing_menus(&self, s: &mut S, tx: &mut Tx) {
        let overlays = (self.window.read)(s);
        let mut panels: Vec<&'static str> =
            overlays.navigation_menu(self.menu).into_iter().collect();
        panels.extend(panels_around(overlays, self.within));
        let Some(&outer) = panels.last() else {
            return;
        };
        let inside = (panels.iter()).any(|trigger| tx.focus_within(&Keys::new(trigger).popup()));
        let spot = spot(self.window, outer);
        let close = Input::Close(CloseReason::Selection);
        let change = popup::transact(s, tx.clock(), spot, |_, popup| popup.apply(close));
        if inside {
            popup::carry_return(tx, ReturnTo::Trigger(outer), spot.policy, change);
        }
    }

    fn trigger_key(&self, s: &mut S, trigger: &'static str, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if popup::is_return(ev, tx) {
            self.press(s, trigger, Opener::Keyboard(OpeningKey::Enter), tx);
            return true;
        }
        self.item_key(s, trigger, ev, tx)
    }

    fn item_key(&self, s: &mut S, from: &'static str, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if ev.key == Key::Escape {
            return self.escape_from_item(s, tx);
        }
        let Some(press) = keys::press(ev, tx) else {
            return false;
        };
        match bar_key(press.key, press.mods, self.bar.orientation, self.dir) {
            Some(BarKey::Move(step)) => {
                if let Some(to) = self.bar.step(from, step) {
                    tx.focus(to, true);
                }
                true
            }
            Some(BarKey::Open) if self.opens(from) => {
                self.open_into(s, from, tx);
                true
            }
            Some(BarKey::Open) | None => false,
        }
    }

    fn opens(&self, key: &str) -> bool {
        let enabled = ItemKind::Trigger { disabled: false };
        (self.bar.items.iter()).any(|item| item.key == key && item.kind == enabled)
    }

    fn open_into(&self, s: &mut S, trigger: &'static str, tx: &mut Tx) {
        let down = Opener::Keyboard(OpeningKey::Down);
        let overlays = (self.window.write)(s);
        let opened = overlays.open_navigation(trigger, down, tx.clock());
        wake(overlays, tx);
        let panel = stops(Keys::new(trigger));
        match opened {
            true => tx.focus_when_shown(panel, true),
            false => tx.focus(panel, true),
        }
    }

    fn escape_from_item(&self, s: &mut S, tx: &mut Tx) -> bool {
        let overlays = (self.window.read)(s);
        let open = overlays.navigation_menu(self.menu);
        let Some(open) = open.filter(|_| overlays.tooltip().is_none()) else {
            return false;
        };
        close_panel(self.window, s, open, CloseReason::Escape, tx);
        true
    }

    fn panel_key(
        self: Rc<Self>,
        trigger: &'static str,
        links: Rc<std::cell::RefCell<Vec<String>>>,
    ) -> OnKey<S> {
        Rc::new(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
            let (window, id) = (self.window, PopupId(trigger));
            (window.write)(s).heard_key(id, tx.clock());
            if ev.key == Key::Escape {
                let level = Within::popup(id);
                if layer::escape_at(window, level, s, ev, tx) == EscapeAt::LeftToLevel {
                    close_panel(window, s, trigger, CloseReason::Escape, tx);
                }
                return true;
            }
            let Some(press) = keys::press(ev, tx) else {
                return false;
            };
            let Some(step) = panel_key(press.key, press.mods, self.dir) else {
                return false;
            };
            let links = links.borrow();
            let focused = tx.focused();
            let Some(at) = focused.and_then(|f| links.iter().position(|link| link == f)) else {
                return false;
            };
            if let Some(to) = step_index(links.len(), at, step) {
                tx.focus(links[to].clone(), true);
            }
            true
        })
    }
}
