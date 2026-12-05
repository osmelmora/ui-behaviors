//! A navigation menu is a site's top navigation, a bar of links and triggers where each trigger
//! shows a panel of links, as the WAI-ARIA disclosure navigation menu does. At most one panel of
//! a menu shows, and the pointer moving to another trigger switches to its panel at once.
//!
//! The window's [`Overlays`](crate::overlay::Overlays) runs every menu. An open panel is an
//! open popup there, under [`PopupKind::NavigationMenu`](crate::popup::PopupKind::NavigationMenu),
//! whose id is the key of the trigger it shows from. So it nests, closes and gives focus back as
//! every popup does. The host reports each menu's bar every frame
//! ([`Overlays::set_navigation_menus`](crate::overlay::Overlays::set_navigation_menus)), the
//! pointer over the triggers and the panel
//! ([`Overlays::navigation_pointer`](crate::overlay::Overlays::navigation_pointer)), and presses
//! and keys on a trigger
//! ([`Overlays::press_navigation`](crate::overlay::Overlays::press_navigation),
//! [`Overlays::open_navigation`](crate::overlay::Overlays::open_navigation)). The window's
//! `poll` reads keyboard focus and runs the hover timers. [`bar_key`] and [`panel_key`] say
//! what a key does on a top-level item and in a panel, and [`Bar::step`] where it moves focus.
//! The host places each panel right after its trigger, in the trigger's list item, as the APG
//! example does, so Tab is the host's own.
//!
//! Ported from vercel-labs/ui's `navigationMenu` at commit 35162ea, with its
//! `navigationMenu` popup behavior, `createHoverIntent` and `createSafeArea`:
//!
//! - The pointer resting on a trigger for [`NavigationMenuPolicy::delay`] opens its panel, and
//!   the pointer leaving the trigger first opens nothing. Within [`WARM_FOR`] of a panel
//!   closing, the pointer opens one at once. With [`NavigationMenuPolicy::open_on_hover`] off
//!   the pointer opens nothing, and a press still does. Keyboard focus opens nothing.
//! - The pointer arriving on another trigger while a panel shows switches to its panel at
//!   once, with no delay. A pointer that left the open trigger and crosses other triggers on
//!   its way to the panel switches nothing while the safe area holds it
//!   ([`crate::safe_area`], along [`Orientation::Vertical`] down to a panel under a horizontal
//!   bar and [`Orientation::Horizontal`] across to one beside a vertical bar). Resting [`REST`]
//!   on a crossed trigger switches to it. A move along the bar, three times farther sideways
//!   than toward the panel, is no crossing and switches at once. That is vercel's changeset
//!   `navigation-menu-along-bar`.
//! - A panel the pointer opened closes ([`HoverLeave`]) [`NavigationMenuPolicy::close_delay`]
//!   after the pointer leaves the triggers and the panel. Entering a trigger or the panel
//!   again within it keeps the panel. So does focus in the panel when it runs out, focus in a
//!   popup open inside it too, such as a nested menu's panel, which holds every panel around
//!   it. A panel a press, a key or the app opened never closes for the pointer.
//! - The timers count whole milliseconds, as vercel's do. A delay runs out at its exact
//!   length, and the pointer opens a panel at once only from the moment one closed until just
//!   before [`WARM_FOR`] after, never at a time the clock went back to.
//! - A press on a trigger, or Enter or Space on it, opens its panel, switching from another at
//!   once, and on the open trigger closes it ([`TriggerPress`]). A pointer press on a panel
//!   the pointer opened keeps it, and from then on the pointer no longer closes it.
//! - The arrows along the bar move focus between its top-level triggers and links, Home and
//!   End to the first and last, stopping at the ends. They skip a hidden item and a disabled
//!   trigger. That is vercel's changeset `navigation-menu-hidden-items`. Down on a trigger of a
//!   horizontal bar, or the arrow toward the inline end on one of a vertical bar, opens its
//!   panel and moves focus to the panel's first stop, and a panel with none leaves focus on
//!   the trigger ([`BarKey::Open`]). In a panel, Down and the arrow toward the inline end move
//!   to the next link, Up and the other one to the previous, Home and End to the ends,
//!   stopping there. A key with any modifier is the host's. Right to left mirrors the arrows
//!   that go along the inline axis.
//! - Opening moves no focus. With the panel right after its trigger, Tab from the open
//!   trigger moves into the panel, Tab past its last stop on to the next item, and Shift-Tab
//!   from the stop after the trigger, inside the bar or past it, back into the panel's last
//!   stop. The panel stays open while focus is in the menu. Focus moving anywhere outside the
//!   menu's bar and the panel closes it ([`FocusOut`]), even focus that was never in the menu.
//!   That is vercel's changeset `navigation-menu-tab-out`.
//! - Escape anywhere in the menu, the bar included, closes the panel, and focus goes back to
//!   its trigger. A press outside the bar and the panel closes it ([`OutsidePress`]), as one
//!   even when it took focus. The window losing focus leaves it open.
//! - A link press closes the panel ([`Selection`]), and every menu the link's menu is nested
//!   in, through any popup between them. Focus goes back to the trigger unless the press moved
//!   it.
//! - A menu inside a panel, or inside a popup open in a panel, is nested. Its panel opens
//!   inside the outer one, Escape closes the inner panel first, and the outer one switching or
//!   closing closes it ([`ParentClose`]).
//! - A trigger names its panel while it shows, and says whether it is expanded. A link may be
//!   the current page.
//!
//! Where this differs from vercel:
//!
//! - The safe path from a trigger down to its panel is the close delay alone. vercel also keeps
//!   the panel while the pointer stays inside the area that spans the trigger and the panel.
//! - The host reports the pointer over the triggers only. The safe area starts at the last
//!   point reported over the trigger the pointer left, and a move along the bar compares the
//!   last two points reported. vercel reads the points of the leave and enter events.
//! - The delay is skipped within [`WARM_FOR`] of a close. vercel also skips it while a panel
//!   animates out.
//! - A switch closes the panel that showed ([`Takeover`]) and opens the next one. vercel keeps
//!   its one viewport open and swaps the content in it, with a motion from its item's side.
//!   Focus in the panel that closes goes back to its trigger in both.
//! - vercel renders its panels in one viewport after the list and steers Tab around it, so
//!   that it reads as if it sat after its trigger. Here the host puts it there.
//! - The app can't refuse a change, and gets no reason for an open. vercel's
//!   `onValueChange` hands a reason and a `cancel()`. Its reasons map to [`Opener::Hover`],
//!   [`Opener::Press`], [`Opener::Keyboard`] and [`Opener::Programmatic`] for an open, and to
//!   [`HoverLeave`], [`TriggerPress`], [`Escape`], [`OutsidePress`], [`FocusOut`],
//!   [`Selection`] (vercel's `link-press`), [`ParentClose`] and [`Programmatic`] for a close.
//!   vercel's `close-press` and `find-in-page` have no counterpart.
//! - What needs a browser is left out. That is the viewport's size, the content's motion, the
//!   indicator, content kept mounted or findable while closed, and server rendering.
//! - vercel ignores a touch pointer. Here the host reports only a pointer that hovers.
//!
//! [`HoverLeave`]: crate::popup::CloseReason::HoverLeave
//! [`TriggerPress`]: crate::popup::CloseReason::TriggerPress
//! [`FocusOut`]: crate::popup::CloseReason::FocusOut
//! [`OutsidePress`]: crate::popup::CloseReason::OutsidePress
//! [`Selection`]: crate::popup::CloseReason::Selection
//! [`ParentClose`]: crate::popup::CloseReason::ParentClose
//! [`Takeover`]: crate::popup::CloseReason::Takeover
//! [`Escape`]: crate::popup::CloseReason::Escape
//! [`Programmatic`]: crate::popup::CloseReason::Programmatic

use std::collections::HashMap;

use crate::geometry::{Point, Rect};
use crate::hover::{Held, Hold, Waiting};
use crate::overlay::{PopupId, Within};
use crate::popup::{CloseReason, Opener};
use crate::safe_area::{SafeArea, Verdict};
use crate::{KeyName, LayoutDirection, Mods, Orientation, Step};

/// Seconds after a panel closes in which the pointer opens one with no delay. vercel's.
pub const WARM_FOR: f64 = 0.3;

/// Seconds the pointer rests on a trigger it crossed on its way to the open panel before that
/// trigger's panel takes over. vercel's.
pub const REST: f64 = 0.3;

/// How the pointer opens and closes a menu's panels. Seconds on the host's clock, counted in
/// whole milliseconds. The default is vercel's: 0.05, 0.05, on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NavigationMenuPolicy {
    /// The pointer rests on a trigger this long before its panel opens. Moving to another
    /// trigger while a panel shows switches at once.
    pub delay: f64,
    /// A panel the pointer opened outlives the pointer leaving the triggers and the panel by
    /// this long.
    pub close_delay: f64,
    /// Whether the pointer resting on a trigger opens its panel. A press always does.
    pub open_on_hover: bool,
}

impl Default for NavigationMenuPolicy {
    fn default() -> Self {
        NavigationMenuPolicy {
            delay: 0.05,
            close_delay: 0.05,
            open_on_hover: true,
        }
    }
}

/// What a top-level item of the bar is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ItemKind {
    /// A button that opens and closes a panel. A disabled one never opens, and takes no focus.
    Trigger {
        /// It never opens its panel, takes no focus, and the arrows pass over it.
        disabled: bool,
    },
    /// A link straight to a page, with no panel.
    Link,
}

/// One top-level item of a menu's bar, as the view built it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BarItem {
    /// The host's key for the item. A trigger's is the id of its panel's popup, unique in the
    /// window.
    pub key: &'static str,
    /// A trigger or a link.
    pub kind: ItemKind,
    /// The bar hides it, as a bar too narrow for every item does. It takes no focus, and the
    /// arrows pass over it.
    pub hidden: bool,
}

impl BarItem {
    fn reachable(self) -> bool {
        !self.hidden && self.kind != ItemKind::Trigger { disabled: true }
    }

    fn opens(self) -> bool {
        !self.hidden && self.kind == ItemKind::Trigger { disabled: false }
    }
}

/// A menu's bar, its top-level items in order, for
/// [`Overlays::set_navigation_menus`](crate::overlay::Overlays::set_navigation_menus).
#[derive(Clone, Debug, PartialEq)]
pub struct Bar {
    /// The menu's name, unique in the window.
    pub menu: &'static str,
    /// The top-level items in the order Tab visits them.
    pub items: Vec<BarItem>,
    /// Which arrows move along the bar, and where the panels open, below a horizontal bar and
    /// beside a vertical one.
    pub orientation: Orientation,
    /// How the pointer opens and closes the panels.
    pub policy: NavigationMenuPolicy,
}

impl Bar {
    /// Where `step` moves focus from the item keyed `from`: the next or previous item that is
    /// shown and not a disabled trigger, or the first or last one, stopping at the ends. `None`
    /// when `from` is no such item. O(items).
    pub fn step(&self, from: &str, step: Step) -> Option<&'static str> {
        let reachable: Vec<&'static str> = (self.items.iter())
            .filter(|item| item.reachable())
            .map(|item| item.key)
            .collect();
        let at = reachable.iter().position(|key| *key == from)?;
        let last = reachable.len() - 1;
        let to = match step {
            Step::First => 0,
            Step::Last => last,
            Step::Next => (at + 1).min(last),
            Step::Previous => at.saturating_sub(1),
        };
        Some(reachable[to])
    }

    /// The first item after the item keyed `key` that takes focus, where Tab goes from it, or
    /// from past its open panel. `None` after the last one, or when no item has that key.
    /// O(items).
    pub fn after(&self, key: &str) -> Option<&'static str> {
        let at = self.items.iter().position(|item| item.key == key)?;
        (self.items[at + 1..].iter())
            .find(|item| item.reachable())
            .map(|item| item.key)
    }

    fn opens(&self, key: &str) -> bool {
        self.items
            .iter()
            .any(|item| item.key == key && item.opens())
    }

    fn toward_panel(&self) -> Orientation {
        match self.orientation {
            Orientation::Horizontal => Orientation::Vertical,
            Orientation::Vertical => Orientation::Horizontal,
        }
    }
}

/// What a key does on a top-level trigger or link ([`bar_key`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarKey {
    /// Move focus along the bar ([`Bar::step`]).
    Move(Step),
    /// On a trigger, open its panel and move focus to the panel's first stop.
    Open,
}

/// What `key` does on a top-level item of a bar laid out along `orientation`, in a window laid
/// out in `dir`: the arrows along the bar, Home and End move ([`Step::from_key`]), and Down on
/// a horizontal bar or the arrow toward the inline end on a vertical one opens. `None` for
/// every other key and for a key with any modifier, which is the host's: Alt+Left is Back.
pub fn bar_key(
    key: KeyName<'_>,
    mods: Mods,
    orientation: Orientation,
    dir: LayoutDirection,
) -> Option<BarKey> {
    if mods != Mods::NONE {
        return None;
    }
    let opens = match orientation {
        Orientation::Horizontal => key == KeyName::Down,
        Orientation::Vertical => key == inline_end(dir),
    };
    match opens {
        true => Some(BarKey::Open),
        false => Step::from_key(key, orientation, dir).map(BarKey::Move),
    }
}

/// What `key` does on a link in an open panel, in a window laid out in `dir`: Down and the
/// arrow toward the inline end go to the next link, Up and the other one to the previous,
/// Home and End to the first and last. `None` for every other key and for a key with any
/// modifier.
pub fn panel_key(key: KeyName<'_>, mods: Mods, dir: LayoutDirection) -> Option<Step> {
    if mods != Mods::NONE {
        return None;
    }
    match key {
        KeyName::Home => Some(Step::First),
        KeyName::End => Some(Step::Last),
        KeyName::Down => Some(Step::Next),
        KeyName::Up => Some(Step::Previous),
        key if key == inline_end(dir) => Some(Step::Next),
        key if key == inline_start(dir) => Some(Step::Previous),
        _ => None,
    }
}

/// Where `step` lands from index `at` among `len` links, stopping at the ends. `None` when
/// there are none.
pub fn step_index(len: usize, at: usize, step: Step) -> Option<usize> {
    let last = len.checked_sub(1)?;
    Some(match step {
        Step::First => 0,
        Step::Last => last,
        Step::Next => (at + 1).min(last),
        Step::Previous => at.saturating_sub(1).min(last),
    })
}

fn inline_end(dir: LayoutDirection) -> KeyName<'static> {
    match dir {
        LayoutDirection::LeftToRight => KeyName::Right,
        LayoutDirection::RightToLeft => KeyName::Left,
    }
}

fn inline_start(dir: LayoutDirection) -> KeyName<'static> {
    match dir {
        LayoutDirection::LeftToRight => KeyName::Left,
        LayoutDirection::RightToLeft => KeyName::Right,
    }
}

/// What the pointer did over a menu, as the host reports it. Points are window points.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum NavPointer {
    /// The pointer moved to `at`, over the trigger keyed `item`. The first move after it came
    /// onto the trigger is its arrival.
    Over {
        /// The trigger's key.
        item: &'static str,
        /// Where the pointer is.
        at: Point,
    },
    /// The pointer left the trigger keyed `item`.
    Left {
        /// The trigger's key.
        item: &'static str,
    },
    /// The pointer entered (`true`) or left the open panel.
    Panel(bool),
    /// The open panel is laid out at this rect, for the safe area.
    PanelAt(Rect),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Act {
    Open(&'static str),
    Close(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Aim {
    area: SafeArea,
    takes_over_on_rest: Option<&'static str>,
}

/// Its times are whole milliseconds on the host's clock ([`millis`]).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Hover {
    pointer_on: Option<&'static str>,
    opening: Option<Waiting>,
    close_delay: Option<Hold>,
    aim: Option<Aim>,
    panel: Option<Rect>,
    from: Option<Point>,
    at: Option<Point>,
    closed_at: Option<f64>,
}

/// `seconds` as whole milliseconds, which vercel's timers count: exact in an `f64`, so a delay
/// added to them runs out at its exact length.
fn millis(seconds: f64) -> f64 {
    (seconds * 1000.0).round()
}

#[derive(Clone, Debug)]
struct Menu {
    bar: Bar,
    hover: Hover,
}

impl Menu {
    fn track(&mut self, at: Point) {
        if self.hover.at != Some(at) {
            self.hover.from = self.hover.at;
            self.hover.at = Some(at);
        }
    }

    fn along_bar(&self) -> bool {
        let (Some(from), Some(at)) = (self.hover.from, self.hover.at) else {
            return false;
        };
        let (dx, dy) = ((at.x - from.x).abs(), (at.y - from.y).abs());
        let (toward, sideways) = match self.bar.orientation {
            Orientation::Horizontal => (dy, dx),
            Orientation::Vertical => (dx, dy),
        };
        sideways > toward * 3.0
    }

    fn hoverable(&self, item: &str) -> bool {
        self.bar.policy.open_on_hover && self.bar.opens(item)
    }

    fn hold(&mut self, change: impl FnOnce(&mut Held), now: f64) {
        let grace = millis(self.bar.policy.close_delay);
        if let Some(hold) = &mut self.hover.close_delay {
            hold.set(change, now, grace);
        }
    }

    fn stop(&mut self) {
        self.hover.opening = None;
        self.hover.close_delay = None;
        self.hover.aim = None;
        self.hover.panel = None;
    }

    fn warm(&self, now: f64) -> bool {
        let since_close = self.hover.closed_at.map(|closed| now - closed);
        since_close.is_some_and(|since| (0.0..millis(WARM_FOR)).contains(&since))
    }

    fn restart_close_delay_on_next_leave(&mut self, hold: Hold) {
        self.hover.close_delay = Some(Hold::new(hold.held()));
    }

    fn arrive(
        &mut self,
        item: &'static str,
        within: Within,
        at: Point,
        open: Option<&'static str>,
        now: f64,
    ) -> Option<Act> {
        let Some(open) = open else {
            let delay = match self.warm(now) {
                true => 0.0,
                false => millis(self.bar.policy.delay),
            };
            if delay <= 0.0 {
                return Some(Act::Open(item));
            }
            self.hover.opening = Some(Waiting::new(item, within, now, delay));
            return None;
        };
        self.hold(|held| held.pointer_on_trigger = true, now);
        if open == item {
            return None;
        }
        if !self.along_bar() && self.aim_holds(at, now) {
            if let Some(aim) = &mut self.hover.aim {
                aim.takes_over_on_rest = Some(item);
            }
            return None;
        }
        Some(Act::Open(item))
    }

    fn aim_from(&mut self, apex: Option<Point>) {
        if let (Some(apex), Some(_)) = (apex, self.hover.panel) {
            let area = SafeArea::start_along(apex, self.bar.toward_panel());
            self.hover.aim = Some(Aim {
                area,
                takes_over_on_rest: None,
            });
        }
    }

    fn aim_holds(&mut self, at: Point, now: f64) -> bool {
        let (Some(aim), Some(panel)) = (&mut self.hover.aim, self.hover.panel) else {
            return false;
        };
        match aim.area.track(at, panel, now, millis(REST)) {
            Verdict::Holds => true,
            Verdict::Arrived | Verdict::Left => {
                self.hover.aim = None;
                false
            }
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct NavMenus {
    menus: HashMap<&'static str, Menu>,
    menu_of_item: HashMap<&'static str, &'static str>,
    menu_of_trigger: HashMap<&'static str, &'static str>,
}

impl NavMenus {
    pub(crate) fn set_bars(
        &mut self,
        bars: impl IntoIterator<Item = Bar>,
    ) -> Vec<(PopupId, CloseReason)> {
        let mut menus = HashMap::new();
        let (mut menu_of_item, mut menu_of_trigger) = (HashMap::new(), HashMap::new());
        for bar in bars {
            for item in &bar.items {
                menu_of_item.insert(item.key, bar.menu);
                if let ItemKind::Trigger { .. } = item.kind {
                    menu_of_trigger.insert(item.key, bar.menu);
                }
            }
            let hover = self.menus.remove(bar.menu).map(|m| m.hover);
            let menu = bar.menu;
            let mut kept = Menu {
                bar,
                hover: hover.unwrap_or_default(),
            };
            let on = kept.hover.pointer_on;
            if on.is_some_and(|on| !kept.hoverable(on)) {
                kept.hover.pointer_on = None;
            }
            let opening = kept.hover.opening.map(|waiting| waiting.trigger);
            if opening.is_some_and(|opening| !kept.hoverable(opening)) {
                kept.hover.opening = None;
            }
            menus.insert(menu, kept);
        }
        let mut gone: Vec<(PopupId, CloseReason)> = (self.menu_of_trigger.keys())
            .filter(|key| !menu_of_trigger.contains_key(*key))
            .map(|key| (PopupId(key), CloseReason::TriggerGone))
            .collect();
        let disabled = (menus.values().flat_map(|menu| &menu.bar.items))
            .filter(|item| item.kind == ItemKind::Trigger { disabled: true })
            .map(|item| (PopupId(item.key), CloseReason::Disabled));
        gone.extend(disabled);
        gone.sort_unstable_by_key(|(id, _)| id.0);
        (self.menus, self.menu_of_item, self.menu_of_trigger) =
            (menus, menu_of_item, menu_of_trigger);
        gone
    }

    pub(crate) fn bars(&self) -> impl Iterator<Item = &Bar> {
        self.menus.values().map(|menu| &menu.bar)
    }

    pub(crate) fn bar(&self, menu: &str) -> Option<&Bar> {
        self.menus.get(menu).map(|menu| &menu.bar)
    }

    pub(crate) fn menu_of(&self, trigger: &str) -> Option<&'static str> {
        self.menu_of_trigger.get(trigger).copied()
    }

    pub(crate) fn is_item_of(&self, key: &str, trigger: &str) -> bool {
        let menu = self.menu_of_item.get(key);
        menu.is_some() && menu == self.menu_of_trigger.get(trigger)
    }

    pub(crate) fn opens(&self, trigger: &str) -> bool {
        let bar = self.menu_of(trigger).and_then(|menu| self.bar(menu));
        bar.is_some_and(|bar| bar.opens(trigger))
    }

    fn menu_with(&mut self, trigger: &str) -> Option<&mut Menu> {
        let menu = self.menu_of_trigger.get(trigger)?;
        self.menus.get_mut(menu)
    }

    pub(crate) fn pointer(
        &mut self,
        menu: &str,
        input: NavPointer,
        within: Within,
        open: Option<&'static str>,
        now: f64,
    ) -> Option<Act> {
        let now = millis(now);
        let m = self.menus.get_mut(menu)?;
        match input {
            NavPointer::Over { item, at } => {
                let last = m.hover.at;
                m.track(at);
                if !m.hoverable(item) {
                    return None;
                }
                let arrived = m.hover.pointer_on != Some(item);
                // The host may report the arrival before the pointer leaving the open trigger.
                if arrived && m.hover.pointer_on.is_some() && m.hover.pointer_on == open {
                    m.aim_from(last);
                }
                m.hover.pointer_on = Some(item);
                let crossing = m.hover.aim.is_some() && open.is_some_and(|open| open != item);
                match arrived || crossing {
                    true => m.arrive(item, within, at, open, now),
                    false => None,
                }
            }
            NavPointer::Left { item } => {
                if m.hover.pointer_on == Some(item) {
                    m.hover.pointer_on = None;
                    if open == Some(item) {
                        m.aim_from(m.hover.at);
                    }
                }
                if m.hover
                    .opening
                    .is_some_and(|waiting| waiting.trigger == item)
                {
                    m.hover.opening = None;
                }
                let on = m.hover.pointer_on.is_some();
                m.hold(|held| held.pointer_on_trigger = on, now);
                None
            }
            NavPointer::Panel(inside) => {
                if inside {
                    m.hover.aim = None;
                }
                m.hold(|held| held.pointer_on_content = inside, now);
                None
            }
            NavPointer::PanelAt(rect) => {
                m.hover.panel = Some(rect);
                None
            }
        }
    }

    pub(crate) fn opened(&mut self, trigger: &str, by: Opener, now: f64) {
        let now = millis(now);
        let Some(m) = self.menu_with(trigger) else {
            return;
        };
        m.stop();
        if by == Opener::Hover {
            let pointer_on_trigger = m.hover.pointer_on.is_some();
            let mut hold = Hold::new(Held {
                pointer_on_trigger,
                ..Held::default()
            });
            hold.set(|_| {}, now, millis(m.bar.policy.close_delay));
            m.hover.close_delay = Some(hold);
        }
    }

    pub(crate) fn taken_from_pointer(&mut self, trigger: &str) {
        if let Some(m) = self.menu_with(trigger) {
            m.hover.close_delay = None;
        }
    }

    pub(crate) fn closed(&mut self, trigger: &str, now: f64) {
        if let Some(m) = self.menu_with(trigger) {
            m.stop();
            m.hover.closed_at = Some(millis(now));
        }
    }

    pub(crate) fn due(
        &mut self,
        now: f64,
        showing: impl Fn(&Bar) -> Option<(&'static str, Opener)>,
        focus_in_panel: impl Fn(&'static str) -> bool,
    ) -> Vec<Act> {
        let now = millis(now);
        let mut names: Vec<&'static str> = self.menus.keys().copied().collect();
        names.sort_unstable();
        let mut acts = Vec::new();
        for name in names {
            let Some(m) = self.menus.get_mut(name) else {
                continue;
            };
            let shows = showing(&m.bar);
            if let Some(waiting) = m.hover.opening.filter(|waiting| waiting.is_due(now)) {
                m.hover.opening = None;
                if shows.is_none() && m.hoverable(waiting.trigger) {
                    acts.push(Act::Open(waiting.trigger));
                }
            }
            if let Some(hold) = m.hover.close_delay.filter(|hold| hold.is_due(now)) {
                match shows {
                    Some((trigger, Opener::Hover)) if focus_in_panel(trigger) => {
                        m.restart_close_delay_on_next_leave(hold);
                    }
                    Some((trigger, Opener::Hover)) => acts.push(Act::Close(trigger)),
                    _ => m.hover.close_delay = None,
                }
            }
            if let Some(aim) = m.hover.aim.filter(|aim| aim.area.expired(now)) {
                m.hover.aim = None;
                let rested = aim.takes_over_on_rest.filter(|crossed| {
                    m.hover.pointer_on == Some(*crossed)
                        && m.hoverable(crossed)
                        && shows.is_some_and(|(open, _)| open != *crossed)
                });
                acts.extend(rested.map(Act::Open));
            }
        }
        acts
    }

    pub(crate) fn next_wake(&self) -> Option<f64> {
        (self.menus.values())
            .flat_map(|m| {
                let opening = m.hover.opening.map(|waiting| waiting.due);
                let hold = m.hover.close_delay.and_then(|hold| hold.hides_at());
                let aim = m.hover.aim.and_then(|aim| aim.area.rests_at());
                [opening, hold, aim]
            })
            .flatten()
            .min_by(f64::total_cmp)
            .map(|due| due / 1000.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(key: &'static str, kind: ItemKind) -> BarItem {
        BarItem {
            key,
            kind,
            hidden: false,
        }
    }

    const ENABLED: ItemKind = ItemKind::Trigger { disabled: false };

    fn bar(items: Vec<BarItem>) -> Bar {
        Bar {
            menu: "main",
            items,
            orientation: Orientation::Horizontal,
            policy: NavigationMenuPolicy::default(),
        }
    }

    const LTR: LayoutDirection = LayoutDirection::LeftToRight;
    const RTL: LayoutDirection = LayoutDirection::RightToLeft;
    const SHIFT: Mods = Mods {
        shift: true,
        ..Mods::NONE
    };

    #[test]
    fn a_horizontal_bar_moves_with_left_and_right_mirrored_right_to_left_and_opens_with_down() {
        let h = Orientation::Horizontal;
        let key = |key, dir| bar_key(key, Mods::NONE, h, dir);
        assert_eq!(key(KeyName::Right, LTR), Some(BarKey::Move(Step::Next)));
        assert_eq!(key(KeyName::Left, LTR), Some(BarKey::Move(Step::Previous)));
        assert_eq!(key(KeyName::Left, RTL), Some(BarKey::Move(Step::Next)));
        assert_eq!(key(KeyName::Down, LTR), Some(BarKey::Open));
        assert_eq!(key(KeyName::Up, LTR), None);
    }

    #[test]
    fn a_vertical_bar_moves_with_up_and_down_and_opens_toward_the_inline_end() {
        let v = Orientation::Vertical;
        let key = |key, dir| bar_key(key, Mods::NONE, v, dir);
        assert_eq!(key(KeyName::Down, LTR), Some(BarKey::Move(Step::Next)));
        assert_eq!(key(KeyName::Up, RTL), Some(BarKey::Move(Step::Previous)));
        assert_eq!(key(KeyName::Right, LTR), Some(BarKey::Open));
        assert_eq!(key(KeyName::Left, RTL), Some(BarKey::Open));
        assert_eq!(key(KeyName::Left, LTR), None);
    }

    #[test]
    fn home_and_end_go_to_the_ends_of_the_bar_and_of_a_panel() {
        let h = Orientation::Horizontal;
        assert_eq!(
            bar_key(KeyName::Home, Mods::NONE, h, LTR),
            Some(BarKey::Move(Step::First))
        );
        let v = Orientation::Vertical;
        assert_eq!(
            bar_key(KeyName::End, Mods::NONE, v, LTR),
            Some(BarKey::Move(Step::Last))
        );
        assert_eq!(panel_key(KeyName::Home, Mods::NONE, LTR), Some(Step::First));
        assert_eq!(panel_key(KeyName::End, Mods::NONE, RTL), Some(Step::Last));
    }

    #[test]
    fn in_a_panel_down_and_the_inline_end_go_forward_mirrored_right_to_left() {
        let key = |key, dir| panel_key(key, Mods::NONE, dir);
        assert_eq!(key(KeyName::Down, LTR), Some(Step::Next));
        assert_eq!(key(KeyName::Right, LTR), Some(Step::Next));
        assert_eq!(key(KeyName::Left, RTL), Some(Step::Next));
        assert_eq!(key(KeyName::Up, LTR), Some(Step::Previous));
        assert_eq!(key(KeyName::Right, RTL), Some(Step::Previous));
        assert_eq!(key(KeyName::Tab, LTR), None);
    }

    #[test]
    fn keys_with_a_modifier_are_left_to_the_host() {
        let h = Orientation::Horizontal;
        for mods in [
            SHIFT,
            Mods {
                alt: true,
                ..Mods::NONE
            },
            Mods {
                primary: true,
                ..Mods::NONE
            },
            Mods {
                secondary: true,
                ..Mods::NONE
            },
        ] {
            assert_eq!(bar_key(KeyName::Left, mods, h, LTR), None, "{mods:?}");
            assert_eq!(bar_key(KeyName::Down, mods, h, LTR), None, "{mods:?}");
            assert_eq!(panel_key(KeyName::Down, mods, LTR), None, "{mods:?}");
        }
    }

    #[test]
    fn steps_stop_at_the_ends_instead_of_wrapping() {
        assert_eq!(step_index(3, 2, Step::Next), Some(2));
        assert_eq!(step_index(3, 0, Step::Previous), Some(0));
        assert_eq!(step_index(3, 1, Step::Last), Some(2));
        assert_eq!(step_index(3, 1, Step::First), Some(0));
        assert_eq!(step_index(0, 0, Step::Next), None);
        let menu = bar(vec![
            item("products", ENABLED),
            item("resources", ENABLED),
            item("pricing", ItemKind::Link),
        ]);
        assert_eq!(menu.step("pricing", Step::Next), Some("pricing"));
        assert_eq!(menu.step("products", Step::Previous), Some("products"));
        assert_eq!(menu.step("products", Step::Last), Some("pricing"));
        assert_eq!(menu.step("pricing", Step::First), Some("products"));
    }

    #[test]
    fn the_arrows_skip_a_hidden_item_and_a_disabled_trigger() {
        let menu = bar(vec![
            item("learn", ENABLED),
            BarItem {
                hidden: true,
                ..item("blog", ItemKind::Link)
            },
            item("shop", ItemKind::Trigger { disabled: true }),
            item("about", ENABLED),
        ]);
        assert_eq!(menu.step("learn", Step::Next), Some("about"));
        assert_eq!(menu.step("about", Step::Previous), Some("learn"));
        assert_eq!(menu.after("learn"), Some("about"));
        assert_eq!(menu.step("blog", Step::Next), None);
    }
}
