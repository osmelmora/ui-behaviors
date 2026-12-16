use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::rc::Rc;

use rune::{Drag, El, ElementInfo, Tx, el};
use ui_behaviors::drag::THRESHOLD;
use ui_behaviors::{Point, Rect};

use crate::keys::Keys;

/// Each item's key and rect in the window, in the order the view drew the items. `None` for an
/// item a build drew whose rect Rune didn't give it.
pub(crate) type Places<K> = Rc<Vec<(K, Option<Rect>)>>;

/// Each key of `order`, the items in the order shown now, at the rect of the place it holds
/// among `drawn`, the items as a build last drew them, for items of one size.
///
/// An item the app kept holds the place it was drawn at, and one it added holds none. Only the
/// items `moved` holds, the ones the drag moves, change places: they take the drawn places
/// `order` gives them among the others, and the others they passed shift into the places they
/// left, as the next build would draw them. A moved item that left `order`, for another list,
/// leaves its place to the others. O(n) in the keys.
pub(crate) fn at_places<'k, K: Eq + Hash>(
    order: impl IntoIterator<Item = &'k K>,
    moved: impl Fn(&K) -> bool,
    drawn: &'k [(K, Option<Rect>)],
) -> HashMap<&'k K, Rect> {
    let order: Vec<&K> = order.into_iter().collect();
    let shown: HashSet<&K> = order.iter().copied().collect();
    let was_drawn: HashSet<&K> = drawn.iter().map(|(key, _)| key).collect();
    let mut before: HashMap<&K, Vec<&K>> = HashMap::new();
    let mut pending = Vec::new();
    for &key in &order {
        if moved(key) {
            pending.push(key);
        } else if was_drawn.contains(key) && !pending.is_empty() {
            before.insert(key, std::mem::take(&mut pending));
        }
    }
    let mut keys = Vec::with_capacity(order.len());
    let mut places = Vec::with_capacity(drawn.len());
    for (key, rect) in drawn {
        let (kept, moves) = (shown.contains(key), moved(key));
        if kept || moves {
            places.push(*rect);
        }
        if kept && !moves {
            keys.extend(before.remove(key).unwrap_or_default());
            keys.push(key);
        }
    }
    keys.extend(pending);
    (keys.into_iter().zip(places))
        .filter_map(|(key, rect)| Some((key, rect?)))
        .collect()
}

/// An empty, inert child that marks the top left corner of what an adapter's element holds. Every
/// scroll that moves the content moves it too, the scroll of the adapter's own element included,
/// which that element's rect leaves out. It is there right to left too, as what the adapters
/// place from that corner is.
pub(crate) fn origin(keys: Keys) -> El {
    el().key(origin_key(keys))
        .absolute(0.0, 0.0)
        .unmirrored()
        .inert()
        .a11y_hidden()
}

pub(crate) fn origin_key(keys: Keys) -> String {
    keys.part("origin")
}

/// `copy` as a child for the [`origin`], placed `travel` window points from `start`, where the
/// item it copies was in the window. `None` until a build reads where the origin is. Rune
/// measures how far an element scrolls by its direct children, so inside the origin the copy
/// gives a list that scrolls itself nothing more to scroll to.
pub(crate) fn floating(keys: Keys, copy: El, start: Rect, travel: [f32; 2]) -> Option<El> {
    let [ox, oy, _, _] = rune::memo::window_layout(&origin_key(keys))?;
    let (x, y) = (start.x as f32 - ox, start.y as f32 - oy);
    let copy = copy
        .key(keys.part("preview"))
        .absolute(x + travel[0], y + travel[1])
        .unmirrored()
        .size(start.w as f32, start.h as f32)
        .raise()
        .inert()
        .a11y_hidden();
    Some(copy)
}

/// Hands `f`, after the handler and before the next input's, where `d`'s pointer is on the
/// content the [`origin`] marks, in window points from it. A drag measured by it counts the
/// content that scrolled under the pointer as well as how far the pointer went. The origin is
/// where `Tx::read_layout` puts it, which counts a scroll unscaled. An origin that isn't drawn
/// leaves the pointer in the window.
pub(crate) fn read_over_content<S: 'static>(
    tx: &mut Tx,
    keys: Keys,
    d: &Drag,
    f: impl FnOnce(&mut S, Point) + 'static,
) {
    let [x, y] = d.window_point().map(f64::from);
    tx.read_layout(origin_key(keys), move |s: &mut S, rect, _: &mut Tx| {
        let [ox, oy, _, _] = rect.unwrap_or_default().map(f64::from);
        f(s, Point::new(x - ox, y - oy));
    });
}

/// The pointer is still within the threshold of its press in the window, however far the content
/// scrolled under it, so a wheel over a held press picks nothing up.
pub(crate) fn within_threshold(d: &Drag) -> bool {
    f64::from(d.dx).hypot(f64::from(d.dy)) < THRESHOLD
}

/// Queues, after the handler, `Tx::read_layout` of the element keyed `owner` and then
/// `Tx::read_elements`, and hands `f` the elements placed as [`Placed`] says. Rune runs both on
/// the handler's `Tx`, in the order queued, before the next input's handler.
pub(crate) fn read_placed<S: 'static>(
    tx: &mut Tx,
    owner: &str,
    f: impl FnOnce(&mut S, &Placed<'_>) + 'static,
) {
    let laid = Rc::new(Cell::new(None));
    let into = Rc::clone(&laid);
    tx.read_layout(owner, move |_: &mut S, rect, _: &mut Tx| into.set(rect));
    let owner = owner.to_owned();
    tx.read_elements(move |s: &mut S, elements: &[ElementInfo], _: &mut Tx| {
        f(s, &Placed::new(elements, &owner, laid.get()));
    });
}

/// The elements of the last presented frame, and where Rune's layout puts one of them, the
/// owner, in the window.
///
/// `rune::memo::window_layout` gives a view an element's layout `target` moved by every scroll
/// above it up to the nearest element `El::anchored` places, and that element to where its
/// anchor, scrolled as it is now, and the window put it. `ElementInfo` doesn't hold that place,
/// and its `scrolled` counts the anchor's scrolls instead. `El::raise` moves nothing. So
/// [`Placed::window`] takes the owner's rect from `Tx::read_layout` and places an element of the
/// owner's subtree from it.
///
/// `ElementInfo::scrolled` counts a scroll's offset at the scale its scroll area draws at, and
/// layout counts it unscaled. An element's own scale doesn't change what it counts.
pub(crate) struct Placed<'a> {
    pub(crate) elements: &'a [ElementInfo],
    owner: Option<(&'a ElementInfo, [f32; 2])>,
    scaled_scrolls: Vec<&'a ElementInfo>,
}

impl<'a> Placed<'a> {
    fn new(elements: &'a [ElementInfo], owner: &str, laid: Option<[f32; 4]>) -> Self {
        let element = elements.iter().find(|e| e.key.as_deref() == Some(owner));
        let owner = element.zip(laid).map(|(e, [x, y, _, _])| (e, [x, y]));
        let scaled_scrolls = match owner {
            Some((owner, _)) => (elements.iter())
                .filter(|e| e.scroll_axes.contains(&true) && e.scale != 1.0)
                .filter(|e| e.path == owner.path || holds(&owner.path, &e.path))
                .collect(),
            None => Vec::new(),
        };
        Placed {
            elements,
            owner,
            scaled_scrolls,
        }
    }

    /// Where `rune::memo::window_layout` puts `e`, an element of the owner's subtree that
    /// nothing between them anchors: the owner's rect, moved by how far `e`'s `target` lies from
    /// the owner's, less the scrolls between them. `None` when the owner isn't listed, or when a
    /// scroll area from the owner down to `e`, the owner included, draws under a scale other
    /// than 1 and has scrolled `e`.
    pub(crate) fn window(&self, e: &ElementInfo) -> Option<Rect> {
        self.window_scrolled_as(e, e)
    }

    /// [`Placed::window`] of `e` as if only the scrolls that carry `by` carried it.
    pub(crate) fn window_scrolled_as(&self, e: &ElementInfo, by: &ElementInfo) -> Option<Rect> {
        let (owner, [ox, oy]) = self.owner?;
        let scaled =
            |scroll: &&ElementInfo| holds(&scroll.path, &by.path) && by.scrolled != scroll.scrolled;
        if self.scaled_scrolls.iter().any(scaled) {
            return None;
        }
        let sx = by.scrolled[0] - owner.scrolled[0];
        let sy = by.scrolled[1] - owner.scrolled[1];
        let [x, y, w, h] = e.target;
        let [tx, ty, _, _] = owner.target;
        let rect = [ox + x - tx - sx, oy + y - ty - sy, w, h];
        Some(Rect::from_xywh_f32(rect))
    }
}

/// Rune joins an element's path to its parent's with `/`, and escapes a `/` in a key.
pub(crate) fn holds(outer: &str, inner: &str) -> bool {
    inner
        .strip_prefix(outer)
        .is_some_and(|rest| rest.starts_with('/'))
}
