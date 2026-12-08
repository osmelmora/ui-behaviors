//! Rectangle selection, as on a desktop or a design canvas, as vercel's `createLasso`
//! (`packages/core/src/foundation/selection/lasso.ts`). A drag on the surface's empty space
//! draws a rectangle, and every selectable item the rectangle touches is selected. Only the
//! release hands the selection to the app, once. Escape and a cancel let go without selecting.
//!
//! The rules follow vercel:
//!
//! - A press on the surface itself starts a rectangle once the pointer travels [`THRESHOLD`]
//!   points, so a click stays a click. The host starts a press only from the surface's own
//!   space, never from an item on it.
//! - The press reads each selectable item's rect once, in the surface's points, so a drag
//!   measures nothing. An item [`Lasso::press`]'s `selectable` refuses is never selected.
//! - The [`Draft`] spans the press and the pointer. It touches an item when each of its edges is
//!   strictly inside the item's opposite edge: its left less than the item's right, its right
//!   greater than the item's left, and the same for its top and bottom, as vercel's `touches`
//!   compares them. So an item whose edge only meets the draft's edge isn't touched, and an item
//!   with no width or height strictly inside the draft is.
//! - With Shift held at the press, the draft's keys are the selection from the press, then the
//!   items touched in the order the host gave them, each key once. Without Shift, they are the
//!   items touched.
//! - The release commits the draft's keys as the new selection, an empty one too, which clears
//!   the selection. The app takes or refuses it. The host says the count only when the app takes
//!   it, and says it politely: "1 item selected." or "3 items selected." in vercel's English.
//! - A release before the threshold, Escape and a cancel commit nothing.
//!
//! # Differences from vercel
//!
//! - The draft lives here, and [`Lasso::draft`] gives it for the host to draw. Vercel keeps it
//!   in the primitive's state and gives it to the rectangle's element as a `style` attribute.
//!   The host draws the rectangle and finds the items with their rects, which vercel's
//!   `elements` query reads from the page.
//! - The threshold is a distance ([`THRESHOLD`]). Vercel's waits for 3 points along either axis.
//! - The host handles the pointer's events, such as which press starts a rectangle, capture,
//!   pointer types and buttons. Escape ends a press through [`Lasso::end`] with
//!   [`DragEnd::Cancel`]. Vercel's drag listens for Escape itself once the drag has started. A
//!   press while a press is still open cancels that press first, as vercel's drag session does
//!   for a release it missed.
//! - [`Lasso::end`] returns the keys, and the host asks the app to take them. Vercel's `set`
//!   gets them with the reason `"lasso"`, the only reason a lasso gives.
//!
//! A press costs O(n) in the items plus O(m) in the selection it reads, a pointer move O(n + m),
//! and an end O(n + m), as it drops what the press read. [`Lasso::touches`] and [`Lasso::draft`]
//! cost O(1). A lasso is `Send` and `Sync` exactly when `K` is both.

use std::collections::HashSet;
use std::hash::Hash;

use crate::drag::{DragEnd, DragId, DragMove, DragOutcome, DragSession, THRESHOLD};
use crate::geometry::{Point, Rect};

/// The rectangle being drawn, in the surface's points, and what it selects so far, as vercel's
/// `LassoDraft`. The host draws it from (`left`, `top`) to (`right`, `bottom`).
#[derive(Clone, Debug, PartialEq)]
pub struct Draft<K> {
    /// The left edge: the lesser x of the press and the pointer.
    pub left: f64,
    /// The top edge: the lesser y of the press and the pointer.
    pub top: f64,
    /// The right edge: the greater x of the press and the pointer.
    pub right: f64,
    /// The bottom edge: the greater y of the press and the pointer.
    pub bottom: f64,
    /// What the release selects: with Shift held at the press, the selection from the press, then
    /// the items the rectangle touches, in the order the host gave them, each key once.
    pub keys: Vec<K>,
}

#[derive(Clone, Debug)]
struct Press<K> {
    base: Vec<K>,
    base_keys: HashSet<K>,
    items: Vec<(K, Rect)>,
    draft: Option<Draft<K>>,
    keys: HashSet<K>,
}

impl<K: Clone + Eq + Hash> Press<K> {
    fn draw(&mut self, from: Point, to: Point) {
        let mut keys = self.base_keys.clone();
        let mut draft = Draft {
            left: from.x.min(to.x),
            top: from.y.min(to.y),
            right: from.x.max(to.x),
            bottom: from.y.max(to.y),
            keys: self.base.clone(),
        };
        for (key, rect) in &self.items {
            if overlaps(&draft, *rect) && keys.insert(key.clone()) {
                draft.keys.push(key.clone());
            }
        }
        self.draft = Some(draft);
        self.keys = keys;
    }
}

fn overlaps<K>(draft: &Draft<K>, item: Rect) -> bool {
    draft.left < item.right()
        && draft.right > item.x
        && draft.top < item.bottom()
        && draft.bottom > item.y
}

/// A surface's rectangle selection: the press, if any, and its draft. `K` is the items' key. The
/// app owns the selection and the items, and gives them at each press.
#[derive(Clone, Debug)]
pub struct Lasso<K> {
    drags: DragSession<Press<K>, ()>,
}

impl<K: Clone + Eq + Hash> Default for Lasso<K> {
    fn default() -> Self {
        Lasso::new()
    }
}

impl<K: Clone + Eq + Hash> Lasso<K> {
    /// No press.
    pub fn new() -> Self {
        Lasso {
            drags: DragSession::with_slop(THRESHOLD).unwrap_or_default(),
        }
    }

    /// The rectangle being drawn. `None` until the press passes the threshold.
    pub fn draft(&self) -> Option<&Draft<K>> {
        self.drags.active_data()?.draft.as_ref()
    }

    /// Whether the draft holds `key`: an item the rectangle touches, or with Shift one selected
    /// at the press. `false` while no rectangle is drawn. For an item's look while drawing.
    pub fn touches(&self, key: &K) -> bool {
        self.draft().is_some()
            && self
                .drags
                .data()
                .is_some_and(|press| press.keys.contains(key))
    }

    /// The open press's token, pending or drawing.
    pub fn drag_id(&self) -> Option<DragId> {
        self.drags.id()
    }

    /// A pointer pressed the surface itself at `at`, in the surface's points, with `shift` held.
    /// `items` are the surface's items with their rects in the surface's points, in the order the
    /// draft lists them. Those `selectable` refuses take no part. `selected` is the selection
    /// now, which the draft starts with when `shift` is held and which is left unread otherwise.
    /// A press while another is open cancels that one, at the cost [`Lasso::end`] gives. `None`
    /// when `at` isn't finite, and nothing changes. O(n) in the items plus O(m) in the selection.
    pub fn press(
        &mut self,
        at: Point,
        shift: bool,
        selected: impl IntoIterator<Item = K>,
        items: impl IntoIterator<Item = (K, Rect)>,
        selectable: impl Fn(&K) -> bool,
    ) -> Option<DragId> {
        if !at.is_finite() {
            return None;
        }
        let mut base_keys = HashSet::new();
        let base: Vec<K> = match shift {
            true => (selected.into_iter())
                .filter(|key| base_keys.insert(key.clone()))
                .collect(),
            false => Vec::new(),
        };
        let press = Press {
            base,
            base_keys,
            items: items
                .into_iter()
                .filter(|(key, _)| selectable(key))
                .collect(),
            draft: None,
            keys: HashSet::new(),
        };
        Some(self.drags.begin(at, press, ())?.id)
    }

    /// The pointer of press `id` moved to `at`, in the surface's points. Once past the threshold
    /// the draft spans the press and `at`, and lists what it touches. A token that isn't the open
    /// press's, or a point that isn't finite, changes nothing. O(n + m) in the items and the
    /// selection read at the press.
    pub fn drag_to(&mut self, id: DragId, at: Point) {
        match self.drags.update(id, at) {
            DragMove::Ignored | DragMove::Pending => {}
            DragMove::Activated { origin, at, data } | DragMove::Moved { origin, at, data } => {
                data.draw(origin, at)
            }
        }
    }

    /// Press `id` ends, released with [`DragEnd::Commit`] or cancelled. A release returns the
    /// draft's keys, the last move's, for the app to take as its selection. A cancel and a
    /// release before the threshold return `None`. O(n + m) in the items and the selection the
    /// press holds, as it drops them.
    #[must_use = "a release hands back the selection to ask the app for"]
    pub fn end(&mut self, id: DragId, end: DragEnd) -> Option<Vec<K>> {
        let DragOutcome::Committed { data, .. } = self.drags.end(id, end)? else {
            return None;
        };
        Some(data.draft?.keys)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shapes() -> Vec<(&'static str, Rect)> {
        let at = [
            ("Circle", 24.0, 24.0),
            ("Square", 134.0, 36.0),
            ("Dot", 70.0, 130.0),
            ("Tile", 206.0, 116.0),
        ];
        (at.into_iter())
            .map(|(key, x, y)| (key, Rect::new(x, y, 56.0, 56.0)))
            .collect()
    }

    fn photos() -> Vec<(&'static str, Rect)> {
        let names = ["Beach", "Forest", "City", "Desert", "Lake", "Snow"];
        let column = (320.0 - 2.0 * 12.0 - 2.0 * 12.0) / 3.0;
        (names.into_iter().enumerate())
            .map(|(i, key)| {
                let (row, col) = ((i / 3) as f64, (i % 3) as f64);
                let rect = Rect::new(
                    12.0 + col * (column + 12.0),
                    12.0 + row * 76.0,
                    column,
                    64.0,
                );
                (key, rect)
            })
            .collect()
    }

    fn every(_: &&'static str) -> bool {
        true
    }

    fn drag(
        lasso: &mut Lasso<&'static str>,
        from: (f64, f64),
        to: (f64, f64),
        shift: bool,
        selected: &[&'static str],
        items: &[(&'static str, Rect)],
    ) -> DragId {
        let id = lasso
            .press(
                Point::new(from.0, from.1),
                shift,
                selected.to_vec(),
                items.to_vec(),
                every,
            )
            .unwrap();
        for step in 1..=8 {
            let t = f64::from(step) / 8.0;
            let at = Point::new(from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t);
            lasso.drag_to(id, at);
        }
        id
    }

    #[test]
    fn a_rectangle_selects_the_shapes_it_touches_as_vercel_s_spec_does() {
        let mut lasso = Lasso::new();
        let id = drag(&mut lasso, (8.0, 8.0), (200.0, 70.0), false, &[], &shapes());
        assert_eq!(lasso.draft().unwrap().keys, ["Circle", "Square"]);
        assert_eq!(
            lasso.end(id, DragEnd::Commit),
            Some(vec!["Circle", "Square"])
        );
        assert_eq!(lasso.draft(), None);
    }

    #[test]
    fn escape_lets_go_of_a_rectangle_without_selecting() {
        let mut lasso = Lasso::new();
        let id = drag(
            &mut lasso,
            (300.0, 200.0),
            (40.0, 100.0),
            false,
            &[],
            &shapes(),
        );
        assert_eq!(lasso.draft().unwrap().keys, ["Dot", "Tile"]);
        assert_eq!(lasso.end(id, DragEnd::Cancel), None);
        assert_eq!(lasso.draft(), None);
        assert_eq!(lasso.drag_id(), None);
    }

    #[test]
    fn locked_photos_stay_out_of_a_rectangle_over_every_photo() {
        let mut lasso = Lasso::new();
        let locked = ["City", "Lake"];
        let id = lasso
            .press(Point::new(4.0, 4.0), false, [], photos(), |key| {
                !locked.contains(key)
            })
            .unwrap();
        lasso.drag_to(id, Point::new(316.0, 160.0));
        let keys = lasso.end(id, DragEnd::Commit).unwrap();
        assert_eq!(keys, ["Beach", "Forest", "Desert", "Snow"]);
    }

    #[test]
    fn the_rectangle_spans_the_press_and_the_pointer_whichever_way_it_goes() {
        let mut lasso = Lasso::new();
        drag(&mut lasso, (100.0, 100.0), (40.0, 160.0), false, &[], &[]);
        let draft = lasso.draft().unwrap();
        let sides = (draft.left, draft.top, draft.right, draft.bottom);
        assert_eq!(sides, (40.0, 100.0, 100.0, 160.0));
    }

    #[test]
    fn an_item_whose_edge_only_meets_the_rectangle_s_edge_is_not_touched() {
        let items = [
            ("Left", Rect::new(0.0, 20.0, 10.0, 10.0)),
            ("Right", Rect::new(50.0, 20.0, 10.0, 10.0)),
            ("Above", Rect::new(20.0, 0.0, 10.0, 10.0)),
            ("Below", Rect::new(20.0, 50.0, 10.0, 10.0)),
            ("Inside the right edge", Rect::new(49.5, 30.0, 10.0, 10.0)),
        ];
        let mut lasso = Lasso::new();
        let id = drag(&mut lasso, (10.0, 10.0), (50.0, 50.0), false, &[], &items);
        assert_eq!(
            lasso.end(id, DragEnd::Commit),
            Some(vec!["Inside the right edge"])
        );
    }

    #[test]
    fn an_item_with_no_area_inside_is_touched_and_one_with_a_side_that_is_not_a_number_is_not() {
        let items = [
            ("Point", Rect::new(30.0, 30.0, 0.0, 0.0)),
            ("Point on the edge", Rect::new(50.0, 30.0, 0.0, 0.0)),
            ("Not a number", Rect::new(f64::NAN, 30.0, 4.0, 4.0)),
        ];
        let mut lasso = Lasso::new();
        let id = drag(&mut lasso, (10.0, 10.0), (50.0, 50.0), false, &[], &items);
        assert_eq!(lasso.end(id, DragEnd::Commit), Some(vec!["Point"]));
    }

    #[test]
    fn a_press_that_moves_less_than_the_threshold_draws_and_commits_nothing() {
        let mut lasso = Lasso::new();
        let id = lasso
            .press(Point::new(8.0, 8.0), false, [], shapes(), every)
            .unwrap();
        lasso.drag_to(id, Point::new(10.0, 8.0));
        lasso.drag_to(id, Point::new(8.0, 10.0));
        assert_eq!(lasso.draft(), None);
        assert!(!lasso.touches(&"Circle"));
        assert_eq!(lasso.end(id, DragEnd::Commit), None);
    }

    #[test]
    fn the_first_move_past_the_threshold_draws_the_rectangle() {
        let mut lasso = Lasso::new();
        let id = lasso
            .press(Point::new(82.0, 30.0), false, [], shapes(), every)
            .unwrap();
        lasso.drag_to(id, Point::new(79.0, 30.0));
        assert_eq!(lasso.draft().unwrap().keys, ["Circle"]);
        assert_eq!(lasso.end(id, DragEnd::Commit), Some(vec!["Circle"]));
    }

    #[test]
    fn shift_at_the_press_adds_the_selection_first_each_key_once() {
        let mut lasso = Lasso::new();
        let selected = ["Tile", "Circle", "Tile"];
        let id = drag(
            &mut lasso,
            (8.0, 8.0),
            (200.0, 70.0),
            true,
            &selected,
            &shapes(),
        );
        let keys = lasso.end(id, DragEnd::Commit);
        assert_eq!(keys, Some(vec!["Tile", "Circle", "Square"]));
    }

    #[test]
    fn without_shift_the_selection_from_the_press_takes_no_part() {
        let mut lasso = Lasso::new();
        let id = drag(
            &mut lasso,
            (8.0, 8.0),
            (200.0, 70.0),
            false,
            &["Tile"],
            &shapes(),
        );
        assert_eq!(
            lasso.end(id, DragEnd::Commit),
            Some(vec!["Circle", "Square"])
        );
    }

    #[test]
    fn touches_holds_the_items_touched_and_with_shift_the_selection_from_the_press() {
        let mut lasso = Lasso::new();
        let id = lasso
            .press(Point::new(8.0, 8.0), true, ["Tile"], shapes(), every)
            .unwrap();
        assert!(!lasso.touches(&"Tile"), "a pending press draws nothing");
        lasso.drag_to(id, Point::new(90.0, 90.0));
        let touched: Vec<&str> = (shapes().into_iter())
            .map(|(key, _)| key)
            .filter(|key| lasso.touches(key))
            .collect();
        assert_eq!(touched, ["Circle", "Tile"]);
        let _ = lasso.end(id, DragEnd::Commit);
        assert!(!lasso.touches(&"Circle"));
    }

    #[test]
    fn a_rectangle_over_empty_space_commits_an_empty_selection() {
        let mut lasso = Lasso::new();
        let id = drag(
            &mut lasso,
            (290.0, 10.0),
            (310.0, 20.0),
            false,
            &[],
            &shapes(),
        );
        assert_eq!(lasso.end(id, DragEnd::Commit), Some(vec![]));
    }

    #[test]
    fn the_release_commits_what_the_last_move_showed() {
        let mut lasso = Lasso::new();
        let id = drag(&mut lasso, (8.0, 8.0), (200.0, 70.0), false, &[], &shapes());
        lasso.drag_to(id, Point::new(100.0, 70.0));
        assert_eq!(lasso.end(id, DragEnd::Commit), Some(vec!["Circle"]));
    }

    #[test]
    fn an_item_selectable_refuses_is_never_touched() {
        let mut lasso = Lasso::new();
        let id = lasso
            .press(Point::new(8.0, 8.0), false, [], shapes(), |key| {
                *key != "Square"
            })
            .unwrap();
        lasso.drag_to(id, Point::new(200.0, 70.0));
        assert!(!lasso.touches(&"Square"));
        assert_eq!(lasso.end(id, DragEnd::Commit), Some(vec!["Circle"]));
    }

    #[test]
    fn a_press_while_another_is_open_cancels_it() {
        let mut lasso = Lasso::new();
        let first = drag(&mut lasso, (8.0, 8.0), (200.0, 70.0), false, &[], &shapes());
        let second = lasso
            .press(Point::new(300.0, 200.0), false, [], shapes(), every)
            .unwrap();
        assert_eq!(lasso.draft(), None);
        lasso.drag_to(first, Point::new(300.0, 300.0));
        assert_eq!(lasso.end(first, DragEnd::Commit), None);
        lasso.drag_to(second, Point::new(200.0, 140.0));
        assert_eq!(lasso.end(second, DragEnd::Commit), Some(vec!["Tile"]));
    }

    #[test]
    fn a_point_that_is_not_finite_starts_or_moves_nothing() {
        let mut lasso = Lasso::new();
        let nan = Point::new(f64::NAN, 8.0);
        assert_eq!(lasso.press(nan, false, [], shapes(), every), None);
        assert_eq!(lasso.drag_id(), None);
        let id = drag(&mut lasso, (8.0, 8.0), (100.0, 70.0), false, &[], &shapes());
        lasso.drag_to(id, Point::new(f64::INFINITY, 70.0));
        assert_eq!(lasso.end(id, DragEnd::Commit), Some(vec!["Circle"]));
    }

    fn vercel_draft(
        from: (f64, f64),
        to: (f64, f64),
        base: &[u32],
        items: &[(u32, [f64; 4])],
    ) -> ([f64; 4], Vec<u32>) {
        let rect = [
            from.0.min(to.0),
            from.1.min(to.1),
            from.0.max(to.0),
            from.1.max(to.1),
        ];
        let [left, top, right, bottom] = rect;
        let hit = (items.iter())
            .filter(|(_, [l, t, r, b])| left < *r && right > *l && top < *b && bottom > *t)
            .map(|(key, _)| *key);
        let mut keys: Vec<u32> = Vec::new();
        for key in base.iter().copied().chain(hit) {
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
        (rect, keys)
    }

    struct Lcg(u64);

    impl Lcg {
        fn next(&mut self) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            self.0 >> 33
        }

        fn below(&mut self, n: u64) -> u64 {
            self.next() % n
        }

        fn coordinate(&mut self) -> f64 {
            match self.below(12) {
                0 => f64::NAN,
                1 => 0.0,
                _ => self.below(400) as f64 / 4.0 - 20.0,
            }
        }

        fn size(&mut self) -> f64 {
            match self.below(6) {
                0 => 0.0,
                1 => f64::NAN,
                _ => self.below(160) as f64 / 4.0,
            }
        }
    }

    #[test]
    fn the_draft_matches_vercel_s_lasso_over_random_inputs() {
        let mut rng = Lcg(0x1a55);
        for case in 0..2000 {
            let count = rng.below(9) as u32;
            let items: Vec<(u32, Rect)> = (0..count)
                .map(|key| {
                    let (x, y) = (rng.coordinate(), rng.coordinate());
                    (key, Rect::new(x, y, rng.size(), rng.size()))
                })
                .collect();
            let selectable: Vec<bool> = (0..count).map(|_| rng.below(4) != 0).collect();
            let base: Vec<u32> = (0..rng.below(4)).map(|_| rng.below(12) as u32).collect();
            let shift = rng.below(2) == 0;
            let from = (rng.below(320) as f64 / 2.0, rng.below(320) as f64 / 2.0);
            let travel = 3.0 + rng.below(200) as f64 / 2.0;
            let to = match rng.below(4) {
                0 => (from.0 + travel, from.1 - rng.below(40) as f64 / 4.0),
                1 => (from.0 - travel, from.1 + rng.below(40) as f64 / 4.0),
                2 => (from.0 - rng.below(40) as f64 / 4.0, from.1 + travel),
                _ => (from.0 + rng.below(40) as f64 / 4.0, from.1 - travel),
            };

            let mut lasso = Lasso::new();
            let id = lasso
                .press(
                    Point::new(from.0, from.1),
                    shift,
                    base.clone(),
                    items.clone(),
                    |key| selectable[*key as usize],
                )
                .unwrap();
            lasso.drag_to(id, Point::new(to.0, to.1));
            let draft = lasso.draft().cloned().unwrap();

            let sides = |r: Rect| [r.x, r.y, r.right(), r.bottom()];
            let theirs: Vec<(u32, [f64; 4])> = (items.iter())
                .filter(|(key, _)| selectable[*key as usize])
                .map(|(key, rect)| (*key, sides(*rect)))
                .collect();
            let base = if shift { base.as_slice() } else { &[] };
            let (rect, keys) = vercel_draft(from, to, base, &theirs);
            let ours = [draft.left, draft.top, draft.right, draft.bottom];
            assert_eq!(ours, rect, "case {case}: the rectangle");
            assert_eq!(draft.keys, keys, "case {case}: its keys");
            for key in 0..12 {
                assert_eq!(
                    lasso.touches(&key),
                    keys.contains(&key),
                    "case {case}: {key}"
                );
            }
            assert_eq!(
                lasso.end(id, DragEnd::Commit),
                Some(keys),
                "case {case}: commit"
            );
        }
    }
}
