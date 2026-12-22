use std::borrow::Cow;
use std::collections::HashSet;
use std::fmt::Display;
use std::rc::Rc;

use rune::{Cursor, Cx, Drag, El, KeyEvent, LiveRegion, Phase, Tx, el, text};
use ui_behaviors::drag::{DragEnd, DragId};
use ui_behaviors::moving::{Board, Commit, Message, Reason};
use ui_behaviors::{Move as Model, Point};

use crate::js;
use crate::keys::{self, Keys};
use crate::lens::Lens;
use crate::placed::{origin, read_over_content, within_threshold};

/// One item, for the kit's renderer.
#[non_exhaustive]
pub struct MoveItemView<'a, K> {
    /// The item's key.
    pub key: &'a K,
    /// Its label, which names the item.
    pub label: Cow<'a, str>,
    /// Where the app holds it, which the adapter places it at.
    pub position: Point,
    /// It can't be moved, by key or by pointer.
    pub disabled: bool,
    /// A pointer drags it, by itself or with its group. The adapter draws it moved by the
    /// draft's offset.
    pub dragging: bool,
}

type ItemRender<S, K> = Rc<dyn for<'a> Fn(&S, &MoveItemView<'a, K>) -> El>;
type MessageWords<S, K> = Rc<dyn Fn(&S, &Message<K>, &str) -> String>;
type Group<S, K> = Rc<dyn Fn(&S, &K) -> Vec<K>>;
type Scale<S> = Rc<dyn Fn(&S) -> f64>;
type OnMove<S, K> = Rc<dyn Fn(&mut S, Vec<(K, Point)>, Reason, &mut Tx) -> bool>;

/// A board whose items the user moves in two dimensions, over the items `B` in the app's root
/// state `S`, with its [`ui_behaviors::Move`] stored by the app. The board holds the positions,
/// and each move the user makes reaches [`Move::on_move`] as one change. A cheap descriptor:
/// build it where needed, in `view` and in a handler.
///
/// The board is a `group` named by the app, holding its items in the board's order. Each item
/// is a `group` named by its label, placed at its position from the board's top left corner,
/// left to right whatever the layout direction. Every item is a Tab stop with real focus, and
/// `ui-behaviors` owns its keys ([`ui_behaviors::moving`]). Alt with an arrow nudges the focused
/// item and its group by the step, and Alt with Shift by the large step. Every other key
/// reaches the app. A disabled item reads as disabled, stays a Tab stop and takes no nudge and
/// no drag. While no drag is open, its press, a touch pan from it and Escape go on to the app and
/// the page.
///
/// A press on an item focuses it, without the ring, as a browser's press focuses an element
/// with a tab index. Once the pointer travels 3 points the press drags the item and its group,
/// drawn moved by the pointer's travel over the board divided by [`Move::scale`], so content that
/// scrolls under a still pointer leaves them under it. A release moves them there,
/// landed on the step's grid and inside their bounds. Escape, a window blur, a modal opening or
/// the item leaving the view cancel the drag and put them back, as Rune ends it with a
/// cancelled release. A press on any item while a drag is still open cancels that drag first, as
/// in vercel. An item that turns disabled during its drag keeps it, and the release moves the
/// group read at the pickup, as in vercel. Touch drags at once. A drag scrolls a scroll area
/// around the board, or the board itself, once the app [turns that
/// on](crate#scrolling-while-dragging).
///
/// A drag's pickup costs O(n) in the items plus O(m) in its group, and each later pointer move
/// O(1) in both, before the next view draws the board.
///
/// What a reader hears after a move the app takes is said assertively: "Lemon moved to 148,
/// 76." or "2 items moved to 140, 60.", vercel's words, which [`Move::message`] replaces. A
/// refused move and a cancelled drag say nothing, as in vercel.
///
/// Each item's element key is `scope/row/` followed by its key's `Display` text, as in every
/// adapter in this crate. Keys must display uniquely. After the items the board holds an empty,
/// inert element keyed `scope/origin`, out of the accessibility tree, which a drag reads the
/// board's place from.
///
/// The item takes `role`, `label`, `focusable`, `on_key`, `on_drag`, `aria_disabled`, its
/// absolute place, `unmirrored` and `offset`, and an enabled item touch drags at once and the grab
/// cursor. The kit's look sets none of those. A disabled item takes `on_drag` only while a drag is
/// open, to hear a press that cancels it. Items take no click, since vercel's have no action of
/// their own.
///
/// Where this differs from vercel:
///
/// - Each item is its own Tab stop. Vercel's examples rove between items with plain arrows by
///   spatial focus. [`SpatialFocus`](crate::SpatialFocus) wires elements the app builds, and this
///   adapter builds its own, so the two don't share a board. An app can rove from an `on_key`
///   around the board, which hears every key an item passes on, with
///   [`nearest_in_direction`](ui_behaviors::spatial::nearest_in_direction).
/// - Each item is a `group` named by its label, as a browser exposes vercel's focusable element
///   with a name. Vercel's grouped example also makes the board a `listbox` of selectable
///   `option`s, which this adapter doesn't build.
/// - The draft moves each dragged item with [`El::offset`], vercel's `translate`. The kit sees
///   [`MoveItemView::dragging`], vercel's `data-dragging`, and no `--move-x` or `--move-y`.
/// - A window blur, a modal opening and the item leaving the view cancel a drag, as Rune ends
///   it. Vercel's move keeps a drag through a window blur. Escape also cancels a press still
///   within the threshold, which vercel's ignores until the drag starts.
/// - A touch on an item cancels a mouse drag still open, as Rune hands the pointer to the touch.
///   Vercel's mouse drag goes on to its release.
/// - The travel counts how far the board moved under the pointer, by a scroll or by the app's
///   layout. Vercel's counts only the pointer's own, so its item stays behind when the content
///   scrolls. An app can have the drag scroll a scroll area, and vercel's scrolls none.
/// - A release away from the last move reaches the drag as a move to that point, then the
///   release: Rune marks neither apart from a move the user made. A browser fires a
///   `pointermove` before such a `pointerup` too.
pub struct Move<S, B: Board + ?Sized> {
    wiring: Wiring<S, B>,
    item: ItemRender<S, B::Key>,
}

struct Wiring<S, B: Board + ?Sized> {
    keys: Keys,
    lens: Lens<S, B, Model<B::Key>>,
    on_move: Option<OnMove<S, B::Key>>,
    message: MessageWords<S, B::Key>,
    group: Option<Group<S, B::Key>>,
    scale: Option<Scale<S>>,
}

impl<S, B: Board + ?Sized> Clone for Wiring<S, B> {
    fn clone(&self) -> Self {
        Wiring {
            keys: self.keys,
            lens: self.lens,
            on_move: self.on_move.clone(),
            message: self.message.clone(),
            group: self.group.clone(),
            scale: self.scale.clone(),
        }
    }
}

impl<S: 'static, B> Move<S, B>
where
    B: Board + ?Sized + 'static,
    B::Key: Display + 'static,
{
    /// `scope` keys the board and prefixes its items' keys; unique in the window. A debug build
    /// panics on a scope that holds a `/` or ends in `-popup`, `-start`, `-end` or `-tooltip`.
    pub fn new(scope: &'static str, lens: Lens<S, B, Model<B::Key>>) -> Self {
        Move {
            wiring: Wiring {
                keys: Keys::new(scope),
                lens,
                on_move: None,
                message: Rc::new(|_, message, label| words(message, label)),
                group: None,
                scale: None,
            },
            item: Rc::new(|_, item| el().child(text(item.label.to_string()))),
        }
    }

    /// The kit's look for one item, which the adapter places. It paints
    /// [`MoveItemView::dragging`] and [`MoveItemView::disabled`]. Default: the label as text.
    pub fn item(
        mut self,
        render: impl for<'a> Fn(&S, &MoveItemView<'a, B::Key>) -> El + 'static,
    ) -> Self {
        self.item = Rc::new(render);
        self
    }

    /// What moves with an item, such as the selection when it holds the item. The item moves
    /// only when the group holds it, as in vercel. A drag reads it once, as the pointer passes
    /// the threshold, with the [`ui_behaviors::Move`] in `S` as it was before that move. A nudge
    /// reads it at each key. Default: the item alone. Disabled items stay behind.
    pub fn group(mut self, group: impl Fn(&S, &B::Key) -> Vec<B::Key> + 'static) -> Self {
        self.wiring.group = Some(Rc::new(group));
        self
    }

    /// How many window points one unit of position takes, like a canvas's zoom. A drag divides
    /// the pointer's travel by it, so the item keeps up with the pointer on a board the app draws
    /// scaled. [`Move::view`] reads it, so it is the one the board is drawn at. Default: 1.
    ///
    /// On the plane of a [`Viewport`](crate::Viewport), pass its zoom:
    /// `.scale(|s| s.view.zoom())`. A wheel that pans the canvas during a drag leaves the item
    /// behind until the pointer's next move. A zoom leaves it under the pointer, where the board's
    /// top left corner is the point the app scales about, as at the plane's corner.
    pub fn scale(mut self, scale: impl Fn(&S) -> f64 + 'static) -> Self {
        self.wiring.scale = Some(Rc::new(scale));
        self
    }

    /// The words a reader hears for `message`, with `label` the label of [`Message::key`].
    /// Default: vercel's English, as [`Move`] lists.
    pub fn message(
        mut self,
        words: impl Fn(&S, &Message<B::Key>, &str) -> String + 'static,
    ) -> Self {
        self.wiring.message = Rc::new(words);
        self
    }

    /// Called with each moved item's new position when a drop or a nudge moves items, and why.
    /// The app moves them and returns `true`, or keeps them and returns `false`, which a reader
    /// hears nothing for. Without it, nothing moves.
    pub fn on_move(
        mut self,
        on_move: impl Fn(&mut S, Vec<(B::Key, Point)>, Reason, &mut Tx) -> bool + 'static,
    ) -> Self {
        self.wiring.on_move = Some(Rc::new(on_move));
        self
    }

    /// The board named `name`, holding its items at their positions. The app sizes the board,
    /// and draws it scaled where it passes [`Move::scale`]. `cx` pins `S` to the view's root
    /// state. O(n) in the items, plus O(m) in a drag's group.
    pub fn view(&self, s: &S, _cx: &Cx<S>, name: &str) -> El {
        let (board, model) = (self.wiring.lens.read)(s);
        let draft = model.draft();
        let dragged: HashSet<&B::Key> = draft.iter().flat_map(|d| d.keys.iter()).collect();
        let offset = draft.map_or(Point::default(), |d| d.offset);
        let open = model.drag_id().is_some();
        let items: Vec<El> = (0..board.len())
            .map(|i| {
                let key = board.key(i);
                let view = MoveItemView {
                    dragging: dragged.contains(&key),
                    key: &key,
                    label: board.label(i),
                    position: board.position(i),
                    disabled: board.disabled(i),
                };
                self.item_element(s, &view, offset, open)
            })
            .collect();
        el().key(self.wiring.keys.owner())
            .role("group")
            .label(name)
            .children(items)
            .child(origin(self.wiring.keys))
    }

    fn item_element(
        &self,
        s: &S,
        view: &MoveItemView<'_, B::Key>,
        offset: Point,
        open: bool,
    ) -> El {
        let (on_key, on) = (self.wiring.clone(), view.key.clone());
        let at = view.position;
        let mut item = (self.item)(s, view)
            .key(self.wiring.keys.row(view.key))
            .role("group")
            .label(view.label.to_string())
            .focusable(true)
            .absolute(at.x as f32, at.y as f32)
            .unmirrored()
            .on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| on_key.key(s, &on, ev, tx));
        if view.dragging {
            item = item.offset(offset.x as f32, offset.y as f32);
        }
        if view.disabled {
            item = item.aria_disabled(true);
            if !open {
                return item;
            }
        } else {
            item = item.cursor(Cursor::Grab).touch_drags_at_once();
        }
        let (on_drag, dragged) = (self.wiring.clone(), view.key.clone());
        let drawn_at = self.wiring.scale.as_ref().map_or(1.0, |scale| scale(s));
        item.on_drag(move |s: &mut S, d: &mut Drag, tx: &mut Tx| {
            on_drag.drag(s, &dragged, drawn_at, d, tx)
        })
    }
}

impl<S: 'static, B> Wiring<S, B>
where
    B: Board + ?Sized + 'static,
    B::Key: Display + 'static,
{
    fn group_of(&self, s: &S, on: &B::Key) -> Vec<B::Key> {
        match &self.group {
            Some(group) => group(s, on),
            None => vec![on.clone()],
        }
    }

    fn key(&self, s: &mut S, on: &B::Key, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(press) = keys::press(ev, tx) else {
            return false;
        };
        let (board, model) = (self.lens.read)(s);
        let out = model.on_key(board, on, &press, |k| self.group_of(s, k));
        if let Some(commit) = out.commit {
            self.carry(s, commit, tx);
        }
        keys::show_ring(ev, tx);
        out.handled
    }

    fn pressed(&self, s: &S, on: &B::Key) -> Option<DragId> {
        let (_, model) = (self.lens.read)(s);
        (model.pressed() == Some(on)).then(|| model.drag_id())?
    }

    /// `scale` is the one the board was drawn at, as the place [`read_over_content`] reads is: a
    /// wheel may have zoomed since.
    fn drag(&self, s: &mut S, on: &B::Key, scale: f64, d: &Drag, tx: &mut Tx) {
        tx.instant();
        match d.phase {
            Phase::Down => {
                let (wiring, on) = (self.clone(), on.clone());
                read_over_content(tx, self.keys, d, move |s: &mut S, at| {
                    let (board, model) = (wiring.lens.split)(s);
                    let _ = model.press_scaled(board, &on, at, scale);
                });
            }
            Phase::Move => {
                let Some(id) = self.pressed(s, on) else {
                    return;
                };
                if within_threshold(d) && (self.lens.read)(s).1.draft().is_none() {
                    return;
                }
                let wiring = self.clone();
                read_over_content(tx, self.keys, d, move |s: &mut S, at| {
                    let (board, model) = (wiring.lens.read)(s);
                    let mut model = model.clone();
                    model.drag_to(board, id, at, scale, |k| wiring.group_of(s, k));
                    *(wiring.lens.split)(s).1 = model;
                });
            }
            Phase::Up => {
                let Some(id) = self.pressed(s, on) else {
                    return;
                };
                let end = match d.cancelled() {
                    true => DragEnd::Cancel,
                    false => DragEnd::Commit,
                };
                let (board, model) = (self.lens.split)(s);
                if let Some(commit) = model.end(board, id, end) {
                    self.carry(s, commit, tx);
                }
            }
        }
    }

    fn carry(&self, s: &mut S, commit: Commit<B::Key>, tx: &mut Tx) {
        tx.instant();
        let took = match &self.on_move {
            Some(on_move) => on_move(s, commit.positions, commit.reason, tx),
            None => false,
        };
        if !took {
            return;
        }
        let (board, _) = (self.lens.read)(s);
        let message = &commit.said;
        let label = match board.index_of(&message.key) {
            Some(at) => board.label(at).into_owned(),
            None => message.key.to_string(),
        };
        tx.announce((self.message)(s, message, &label), LiveRegion::Assertive);
    }
}

fn words<K>(message: &Message<K>, label: &str) -> String {
    let name = match message.count {
        0 | 1 => label.to_owned(),
        count => format!("{count} items"),
    };
    let (x, y) = (js::number(message.at.x), js::number(message.at.y));
    format!("{name} moved to {x}, {y}.")
}
