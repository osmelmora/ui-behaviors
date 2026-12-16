//! Spatial focus: a group of items placed anywhere, with one Tab stop, where an arrow goes to the
//! nearest item on screen in its direction and not to the next one in the list. For cards on a
//! board, a ring of actions, a dashboard, or rows that wrap at different widths.
//!
//! A port of `spatial.ts` in vercel-labs/ui, and of the parts of its `roving-focus.ts` a group
//! needs to use it. [`nearest_in_direction`] is the search alone, over plain rects.
//! [`SpatialFocus`] is a group's state: the item that holds its Tab stop.
//!
//! What it keeps from the source:
//!
//! - The search compares the centers of the rects. An item within 45 degrees of the arrow's
//!   direction comes first, and distance to the side counts double, so an item straight ahead
//!   beats a closer one off to the side. An item much wider or taller than its neighbors can have
//!   a center far from the item right beside it, and an arrow may then pass that item. Two items
//!   with one center lie in no direction from each other.
//! - Directions are the screen's: Left is left in either reading direction.
//! - Home and End go to the first and last item in the app's order.
//! - A key with Alt, the primary modifier or the secondary one is the app's, such as Alt with an
//!   arrow to nudge a card. Shift with an arrow moves as the arrow alone does.
//! - Tab enters on the item focused last while it still takes focus, else the first enabled
//!   item, else the first item that takes focus ([`SpatialFocus::stop`]).
//! - A disabled item takes focus by default, as in a [`Toolbar`](crate::Toolbar).
//!   [`DisabledItems::Skipped`] passes over it, as the source's `focusable` option does.
//!
//! Where it differs from the source:
//!
//! - It doesn't decide whether a key with nothing in its direction is consumed.
//!   [`SpatialFocus::step`] returns `None` then, and the host chooses. The source leaves that key
//!   to the browser, which scrolls the page.
//! - The host says where each item is on every step, so there is no `rect` option. An app that
//!   knows its items' places, as on a seat map, passes those.
//! - An item the host has no place for is no target for any key. The source also takes an item
//!   that hasn't rendered yet, and focuses it once it has.
//! - A rect that isn't finite is no target.
//! - Whether a disabled item takes focus is one choice for the whole group, as in a toolbar.
//! - It has no `preferred`, `claims`, `reveal` or `onItemsChange` option.
//!
//! # Example
//!
//! ```
//! use ui_behaviors::spatial::{Arrow, nearest_in_direction};
//! use ui_behaviors::Rect;
//!
//! let cards = [
//!     ("beside", Rect::new(100.0, 0.0, 10.0, 10.0)),
//!     ("below", Rect::new(0.0, 80.0, 10.0, 10.0)),
//! ];
//! let here = Rect::new(0.0, 0.0, 10.0, 10.0);
//! assert_eq!(nearest_in_direction(here, cards, Arrow::Right), Some("beside"));
//! assert_eq!(nearest_in_direction(here, cards, Arrow::Down), Some("below"));
//! assert_eq!(nearest_in_direction(here, cards, Arrow::Up), None);
//! ```

use std::fmt::Debug;
use std::hash::Hash;

use crate::roving::TabStop;
use crate::toolbar::DisabledItems;
use crate::{Collection, Effect, KeyName, KeyPress, Mods, Rect};

/// Which way an arrow key points on screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrow {
    /// Toward the top.
    Up,
    /// Toward the bottom.
    Down,
    /// Toward the left, in either reading direction.
    Left,
    /// Toward the right, in either reading direction.
    Right,
}

/// The key of the item nearest `from` in the direction of `arrow`, or `None` when none lies that
/// way. Only the centers count. An item within 45 degrees of the direction comes before every
/// other one. Among those, and among the others, the distance ahead plus twice the distance to
/// the side decides, and the first of two equals wins. O(n) in the items.
pub fn nearest_in_direction<K>(
    from: Rect,
    items: impl IntoIterator<Item = (K, Rect)>,
    arrow: Arrow,
) -> Option<K> {
    let from = from.center();
    items
        .into_iter()
        .filter_map(|(key, rect)| {
            let at = rect.center();
            let (right, down) = (at.x - from.x, at.y - from.y);
            let (ahead, aside) = match arrow {
                Arrow::Up => (-down, right.abs()),
                Arrow::Down => (down, right.abs()),
                Arrow::Left => (-right, down.abs()),
                Arrow::Right => (right, down.abs()),
            };
            let distance = ahead + 2.0 * aside;
            let outside_the_cone = aside > ahead;
            (ahead > 0.0 && distance.is_finite()).then_some(((outside_the_cone, distance), key))
        })
        .reduce(|best, next| if next.0 < best.0 { next } else { best })
        .map(|(_, key)| key)
}

/// Where one key sends a group's focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpatialStep {
    /// To the nearest item that way.
    Toward(Arrow),
    /// To the first item in the app's order.
    First,
    /// To the last item in the app's order.
    Last,
}

impl SpatialStep {
    /// What `press` means to the group: an arrow, Home or End, with Shift or without. `None` for
    /// every other key, and for one with the primary modifier, Alt or the secondary modifier,
    /// which are the app's.
    pub fn from_key(press: &KeyPress<'_>) -> Option<SpatialStep> {
        let Mods {
            shift: _,
            primary,
            alt,
            secondary,
        } = press.mods;
        if primary || alt || secondary {
            return None;
        }
        match press.key {
            KeyName::Up => Some(SpatialStep::Toward(Arrow::Up)),
            KeyName::Down => Some(SpatialStep::Toward(Arrow::Down)),
            KeyName::Left => Some(SpatialStep::Toward(Arrow::Left)),
            KeyName::Right => Some(SpatialStep::Toward(Arrow::Right)),
            KeyName::Home => Some(SpatialStep::First),
            KeyName::End => Some(SpatialStep::Last),
            _ => None,
        }
    }
}

/// A group's behavior state: the item focus was on last, and whether disabled items take focus.
/// It stores a key, never rows or places: every method takes them as they are now.
#[derive(Clone, Debug)]
pub struct SpatialFocus<K> {
    stop: TabStop<K>,
}

impl<K> Default for SpatialFocus<K> {
    fn default() -> Self {
        SpatialFocus {
            stop: TabStop::default(),
        }
    }
}

impl<K: Clone + Eq + Hash + Debug> SpatialFocus<K> {
    /// With focusable disabled items. Focus has not been in the group yet.
    pub fn new() -> Self {
        SpatialFocus::default()
    }

    /// Whether a disabled item takes focus: [`DisabledItems::Focusable`] by default.
    pub fn with_disabled_items(mut self, disabled: DisabledItems) -> Self {
        self.stop.disabled = disabled;
        self
    }

    /// Whether row `index` of `rows` takes focus: an item, enabled or, with
    /// [`DisabledItems::Focusable`], disabled.
    pub fn takes_focus<C: Collection<Key = K> + ?Sized>(&self, rows: &C, index: usize) -> bool {
        self.stop.takes_focus(rows, index)
    }

    /// The item that holds the group's one Tab stop in `rows` now: the item focus was on last,
    /// while it is listed and takes focus, else the first enabled item, else the first item that
    /// takes focus. `None` when no item takes focus.
    pub fn stop<C: Collection<Key = K> + ?Sized>(&self, rows: &C) -> Option<usize> {
        self.stop.index(rows)
    }

    /// Focus landed on the item holding `key`, by any means: Tab, an arrow, the pointer, the app
    /// or assistive technology. The item holds the Tab stop from now on, while it takes focus.
    /// A row that doesn't take focus is ignored.
    pub fn focused<C: Collection<Key = K> + ?Sized>(&mut self, rows: &C, key: &K) {
        self.stop.focused(rows, key);
    }

    /// Takes `step` from the focused item `on`, with each item where `place` says it is now:
    /// `Focus` of the item it lands on, with its ring, which holds the Tab stop from then on. The
    /// host also scrolls that item into view.
    ///
    /// `place` returns `None` for an item that isn't on screen at all, such as a row a virtual
    /// list hasn't built, and no key lands on that item. Give an item scrolled out of view its
    /// rect: it counts. A rect that isn't finite is no place, for `on` as for any other item. All
    /// rects are in one space, whatever its origin and scale.
    ///
    /// `None`, with nothing changed, when no item lies that way, when `on` has no place, or when
    /// the step lands on `on`. O(n) in the rows.
    pub fn step<C: Collection<Key = K> + ?Sized>(
        &mut self,
        rows: &C,
        on: &K,
        step: SpatialStep,
        place: impl Fn(&K) -> Option<Rect>,
    ) -> Option<Effect<K>> {
        let place = |key: &K| place(key).filter(|rect| rect.is_finite());
        let from = place(on)?;
        let mut placed = (0..rows.len())
            .filter(|&i| self.takes_focus(rows, i))
            .map(|i| rows.key(i))
            .filter_map(|key| place(&key).map(|rect| (key, rect)));
        let target = match step {
            SpatialStep::First => placed.next()?.0,
            SpatialStep::Last => placed.next_back()?.0,
            SpatialStep::Toward(arrow) => nearest_in_direction(from, placed, arrow)?,
        };
        if target == *on {
            return None;
        }
        self.stop.moved_to(target.clone());
        Some(Effect::Focus {
            target,
            visible: true,
        })
    }
}
