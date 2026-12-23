use std::collections::HashMap;
use std::fmt::Display;
use std::rc::Rc;

use rune::{Drag, El, ElementInfo, KeyEvent, LiveRegion, Phase, Tx};
use ui_behaviors::connect::{By, Message, Outcome};
use ui_behaviors::{Collection, Connect as Model, Point, Rect, RowKind};

use crate::keys::{self, Keys};
use crate::lens::Lens;

type Rule<S, K> = Rc<dyn Fn(&S, &K, &K) -> bool>;
type OnConnect<S, K> = Rc<dyn Fn(&mut S, K, K, &mut Tx) -> bool>;
type MessageWords<S, K> = Rc<dyn Fn(&S, &Message<K>) -> String>;

/// How near, in window points, a drag must come to a port's center to snap to it, as vercel's.
const RADIUS: f64 = 28.0;
/// How far a mouse travels on either axis before Rune takes a press for a drag and runs no
/// `on_press`, unless the element sets its own: Rune's `CLICK_SLOP`.
const MOUSE_SLOP: f32 = 4.0;
/// How far a finger travels in any direction before Rune takes a press for a drag: its
/// `TOUCH_SLOP`, which no element changes.
const TOUCH_SLOP: f32 = 8.0;

/// Lines the user draws from one port to another, over the ports `C` in the app's root state
/// `S`, its state a [`ui_behaviors::Connect`] the app stores. For wiring nodes in an editor,
/// relating columns of a schema, or matching words to meanings. The app holds the connections,
/// and each one the user makes reaches [`Connect::on_connect`]. A cheap descriptor: build it where
/// needed, in `view` and in a handler. It holds `Rc` closures, so it is neither `Send` nor `Sync`.
///
/// The ports are the app's own elements, such as dots on the edges of its nodes. Pass each one
/// through [`Connect::port`], lay them out anywhere in one element, and pass that element through
/// [`Connect::board`]. Draw the line inside the board from
/// [`Draft::line`](ui_behaviors::connect::Draft::line), out of the accessibility tree and taking
/// no input, and each port's look from [`ui_behaviors::Connect::role`]. Both are in the board's
/// own points, at any scale it is drawn at.
///
/// - **Drag.** A pointer that travels past the port's click slop ([`Connect::click_slop`]) drags
///   a line out of it. The line snaps to the nearest port that can take it, by its center, within
///   28 window points ([`Connect::radius`]). A release there connects, and a release elsewhere
///   lets go. Escape, a window blur and a modal opening let go, as Rune ends the drag with a
///   cancelled release. A finger drags at once, and never pans a scroll area under the port.
/// - **Press, then press.** A press on a port, by Enter, Space, a click, a tap or a reader's press
///   action, starts a line from it. A press on a port that can take the line connects there.
/// - **Keys.** While a line a press started is open, an arrow on the focused port points it at the
///   nearest port that can take it in that direction, from the port it points at, or from the
///   source, by [`nearest_in_direction`](ui_behaviors::spatial::nearest_in_direction). Enter or
///   Space on the source connects there, and on another port that can take the line connects
///   there. Escape lets go, and focus stays on the port.
/// - **Letting go.** Focus leaving the board lets go of any line. A press on a port that can't
///   take the line starts one from that port in its place, saying only that, and lets go when that
///   port starts none.
/// - A port the app's rule ([`Connect::can_connect`]) leaves no other port to connect to starts
///   nothing. No port takes a line from itself.
///
/// Arrows with nothing open, Tab, Home, End and every key with Alt, Control or Command are the
/// app's.
///
/// # With `SpatialFocus`
///
/// For one Tab stop on the board, with the arrows moving focus between ports while no line is
/// open, make the board a [`SpatialFocus`](crate::SpatialFocus) group over the same rows, with the
/// same scope, so both adapters give each port and the board the same key. Pass each port through
/// `port` first and then through [`SpatialFocus::item`](crate::SpatialFocus::item), so the arrows
/// of an open line reach this one first, and pass the board through `board` and then
/// [`SpatialFocus::group`](crate::SpatialFocus::group). Under another scope, either one's key
/// replaces the other's, and the ports of this one can't be found.
///
/// # What a reader hears
///
/// Each port is a `button` named by [`Collection::label`]. A reader hears vercel's words, said
/// assertively, which [`Connect::message`] replaces: "Connecting from Prompt. Arrows choose a port,
/// Enter connects, Escape cancels." when a press starts a line, "To Answer." when the arrows point
/// it at a port, "Connected Prompt to Answer." once the app takes a connection, and "Canceled."
/// when a line a press started ends with none. A drag's targets and a drag let go say nothing, as
/// in vercel. A refused connection says nothing. The words are taken before the app's
/// `on_connect` runs, so a port it removes is still named.
///
/// Lines are for the eyes, so say the same in words: describe what each port or node connects to,
/// such as `El::description("Connected to Answer.")`, and explain the keys beside the board.
///
/// # Where the ports are
///
/// A line reads every port's place once, when it starts, from the last frame Rune presented
/// (`Tx::read_elements`), in the board's points: each port's rect less the board's, over the
/// board's scale. So a board drawn scaled, as on a [`Viewport`](crate::Viewport)'s plane, snaps
/// within 28 points of the screen at any zoom. A port that isn't drawn, is inert or disabled, or
/// can't take focus takes no line. A drag's pointer is Rune's `Drag::window_point`, less the
/// board's place, over its scale, read at each move, in O(n) in the elements drawn. A press and a
/// release check the ports again first, so a port the app removes or stops drawing while a line is
/// open leaves it then, and a port the app removes from its rows leaves it at the next key too.
///
/// The rule is read for every port when a line starts.
///
/// The app's `on_connect` runs once Rune has read the last frame, on a `Tx` whose clock reads 0
/// and that names no focus, as Rune runs `read_elements`. Code there that needs the time, such as
/// a toast that goes after a while, takes it from the app's own state, not from `tx.clock()`.
///
/// # Removing the board
///
/// A line stays open while the board is drawn and focus is elsewhere, as when a reader's press
/// action starts one. An app that stops drawing the board while a line is open lets go of it
/// itself, with [`ui_behaviors::Connect::let_go`]: no handler of the board runs once it is gone.
///
/// # What it sets
///
/// On a port: its `key`, `role` `button`, `label`, `focusable`, `press_on_return`, `on_press`,
/// `on_drag`, `click_slop` and touch drags at once, all of which it takes, and it chains onto
/// `on_key`. Every port is a Tab stop unless a `SpatialFocus` gives the board one.
/// [`Collection::disabled`] isn't read: the rule says which ports take a line. On the board: its
/// `key`, and it chains onto `on_focus_within_change`.
///
/// Each port's element key is `scope/row/` followed by its key's `Display` text, and the board's
/// is `scope`, as in every adapter in this crate. Keys must display uniquely.
///
/// # Where this differs from vercel
///
/// - A press on a port starts a line and a second press connects, so a pointer that doesn't drag,
///   a tap and a reader's press action draw one, as WCAG 2.5.7 asks. Vercel leaves the start to
///   the app's own keys, as Enter on a node.
/// - Tab moves on and the line stays, so a press on a second port works from the keyboard. Focus
///   leaving the board lets go. Vercel's Tab lets go.
/// - A drag starts only past the port's click slop, so a click stays a press. Vercel's starts at
///   the press, and a click near another port connects to it.
/// - The ports are read once per line, and the rule too. Vercel reads them again at each arrow.
/// - There is no `point` option: the board's own layout is the canvas, at any scale.
/// - The arrows, Enter and Space take a line only while one a press started is open, and a key
///   with Alt, Control or Command is the app's. Vercel's keydown takes any arrow with any line.
/// - There is no `connectMessage` export: a [`Connect::message`] that changes some steps words
///   them all. There is no `start`, `target` or `commit` for the app's code. It drives
///   [`ui_behaviors::Connect`] itself.
pub struct Connect<S, C: Collection + ?Sized> {
    keys: Keys,
    lens: Lens<S, C, Model<C::Key>>,
    rule: Option<Rule<S, C::Key>>,
    on_connect: Option<OnConnect<S, C::Key>>,
    radius: f64,
    click_slop: f32,
    message: Option<MessageWords<S, C::Key>>,
}

impl<S, C: Collection + ?Sized> Clone for Connect<S, C> {
    fn clone(&self) -> Self {
        Connect {
            keys: self.keys,
            lens: self.lens,
            rule: self.rule.clone(),
            on_connect: self.on_connect.clone(),
            radius: self.radius,
            click_slop: self.click_slop,
            message: self.message.clone(),
        }
    }
}

impl<S: 'static, C> Connect<S, C>
where
    C: Collection + ?Sized + 'static,
    C::Key: Display + 'static,
{
    /// `scope` keys the board and prefixes its ports' keys; unique in the window. A debug build
    /// panics on a scope that holds a `/` or ends in `-popup`, `-start`, `-end` or `-tooltip`.
    pub fn new(scope: &'static str, lens: Lens<S, C, Model<C::Key>>) -> Self {
        Connect {
            keys: Keys::new(scope),
            lens,
            rule: None,
            on_connect: None,
            radius: RADIUS,
            click_slop: MOUSE_SLOP,
            message: None,
        }
    }

    /// Whether a line from the first port can end on the second, read for every port when a line
    /// starts. Default: any other port.
    pub fn can_connect(mut self, rule: impl Fn(&S, &C::Key, &C::Key) -> bool + 'static) -> Self {
        self.rule = Some(Rc::new(rule));
        self
    }

    /// Makes the connection from the first port to the second, and returns whether the app took
    /// it. A refused one says nothing. Without it, nothing connects.
    pub fn on_connect(
        mut self,
        on_connect: impl Fn(&mut S, C::Key, C::Key, &mut Tx) -> bool + 'static,
    ) -> Self {
        self.on_connect = Some(Rc::new(on_connect));
        self
    }

    /// How near, in window points, a drag must come to a port's center to snap to it, at any
    /// scale the board is drawn at. Default: 28. For large ports, such as whole cards, base it on
    /// their size.
    pub fn radius(mut self, points: f64) -> Self {
        self.radius = points;
        self
    }

    /// How far, in window points on either axis, a mouse or pen travels from a port before a press
    /// becomes a drag, set on each port as its `El::click_slop`, so Rune runs no press for a drag
    /// and draws no line for a click. Default: Rune's 4. A finger drags past Rune's 8 in any
    /// direction.
    pub fn click_slop(mut self, points: f32) -> Self {
        if points.is_finite() && points > 0.0 {
            self.click_slop = points;
        }
        self
    }

    /// The words a reader hears for `message`. Default: vercel's English, with each port named
    /// by its label, as [`Connect`] lists. Empty words say nothing.
    pub fn message(mut self, words: impl Fn(&S, &Message<C::Key>) -> String + 'static) -> Self {
        self.message = Some(Rc::new(words));
        self
    }

    /// `el`, the element the ports are laid out in, as the board: the line's places are in its
    /// points. Focus leaving it lets go of the line.
    pub fn board(&self, el: El) -> El {
        let wiring = self.clone();
        el.key(self.keys.owner()).chain_on_focus_within_change(
            move |s: &mut S, now: bool, tx: &mut Tx| {
                if !now {
                    wiring.let_go(s, tx);
                }
            },
        )
    }

    /// `el`, the app's element for the port holding `key`, as a port. The type's docs say what is
    /// set on it. An `el` whose `key` no row holds, or whose row is a group header or a separator,
    /// comes back as it was. O(n) in the ports.
    pub fn port(&self, s: &S, key: &C::Key, el: El) -> El {
        let (rows, _) = (self.lens.read)(s);
        let Some(index) =
            (rows.index_of(key)).filter(|&index| rows.row_kind(index) == RowKind::Choice)
        else {
            return el;
        };
        let (on_press, on_drag, on_key) = (self.clone(), self.clone(), self.clone());
        let (pressed, dragged, keyed) = (key.clone(), key.clone(), key.clone());
        el.key(self.keys.row(key))
            .role("button")
            .label(rows.label(index).into_owned())
            .focusable(true)
            .press_on_return()
            .click_slop(self.click_slop)
            .on_press(move |_: &mut S, tx: &mut Tx| on_press.press(&pressed, tx))
            .on_drag(move |s: &mut S, d: &mut Drag, tx: &mut Tx| on_drag.drag(s, &dragged, d, tx))
            .touch_drags_at_once()
            .chain_on_key(keys::shows_ring(
                move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| on_key.key(s, &keyed, ev, tx),
            ))
    }

    fn key(&self, s: &mut S, on: &C::Key, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if tx.focused() != Some(self.keys.row(on).as_str()) {
            return false;
        }
        let Some(press) = keys::press(ev, tx) else {
            return false;
        };
        self.prune(s, None, tx);
        let out = (self.lens.split)(s).1.on_key(&press);
        let took = out != Outcome::Ignored;
        self.carry(s, out, tx);
        took
    }

    /// Ends a line a press started on a port that can take it, and otherwise starts one from
    /// `on`, which replaces the line open, as vercel's `start` does, saying only the start. Both
    /// read the last frame first, so a port no longer drawn takes no line.
    fn press(&self, on: &C::Key, tx: &mut Tx) {
        let (wiring, on) = (self.clone(), on.clone());
        tx.read_elements(move |s: &mut S, elements: &[ElementInfo], tx: &mut Tx| {
            wiring.prune(s, Some(elements), tx);
            let (_, model) = (wiring.lens.split)(s);
            match model.draft().map(|line| line.by()) {
                Some(By::Press) if model.role(&on).is_some() => {
                    let out = model.press(&on);
                    wiring.carry(s, out, tx);
                }
                Some(By::Drag) => {}
                _ => wiring.begin(s, &on, None, elements, tx),
            }
        });
    }

    fn drag(&self, s: &mut S, on: &C::Key, d: &Drag, tx: &mut Tx) {
        tx.instant();
        let (_, model) = (self.lens.split)(s);
        let dragging = (model.draft()).is_some_and(|x| x.by() == By::Drag && x.from() == on);
        let window = d.window_point();
        let (wiring, on) = (self.clone(), on.clone());
        match (d.phase, dragging) {
            (Phase::Move, true) => {
                tx.read_elements(move |s: &mut S, elements: &[ElementInfo], _: &mut Tx| {
                    let Some(at) = wiring.on_board(elements, window) else {
                        return;
                    };
                    let (_, model) = (wiring.lens.split)(s);
                    if model
                        .draft()
                        .is_some_and(|x| x.by() == By::Drag && *x.from() == on)
                    {
                        let _ = model.drag_to(at);
                    }
                });
            }
            (Phase::Move, false) if !self.within_click_slop(d) => {
                tx.read_elements(move |s: &mut S, elements: &[ElementInfo], tx: &mut Tx| {
                    wiring.begin(s, &on, Some(window), elements, tx);
                });
            }
            (Phase::Up, true) if d.cancelled() => self.let_go(s, tx),
            (Phase::Up, true) => {
                tx.read_elements(move |s: &mut S, elements: &[ElementInfo], tx: &mut Tx| {
                    wiring.prune(s, Some(elements), tx);
                    let out = (wiring.lens.split)(s).1.release();
                    wiring.carry(s, out, tx);
                });
            }
            _ => {}
        }
    }

    /// The window point `window` in the board's points, by the board as last drawn.
    fn on_board(&self, elements: &[ElementInfo], [x, y]: [f32; 2]) -> Option<Point> {
        let board = elements
            .iter()
            .find(|e| !e.exiting && e.key.as_deref() == Some(self.keys.owner()))?;
        let ([ox, oy, _, _], k) = (board.rect, board.scale);
        Some(Point::new(f64::from((x - ox) / k), f64::from((y - oy) / k)))
    }

    /// Starts a line from `on`: a press's, or a drag's with the pointer at the window point
    /// `grab`. It replaces the line open, and when `on` starts none, that line lets go.
    fn begin(
        &self,
        s: &mut S,
        on: &C::Key,
        grab: Option<[f32; 2]>,
        elements: &[ElementInfo],
        tx: &mut Tx,
    ) {
        let (rows, _) = (self.lens.read)(s);
        let can_take: Vec<C::Key> = (0..rows.len())
            .filter(|&i| rows.row_kind(i) == RowKind::Choice)
            .map(|i| rows.key(i))
            .filter(|to| to != on && self.rule.as_ref().is_none_or(|rule| rule(s, on, to)))
            .collect();
        let drawn = drawn(elements);
        let Some(board) = drawn.get(self.keys.owner()) else {
            return self.let_go(s, tx);
        };
        let ([ox, oy, _, _], k) = (board.rect, board.scale);
        let place = |key: &C::Key| {
            let port = drawn.get(self.keys.row(key).as_str())?;
            let [x, y, w, h] = takes_a_line(port).then_some(port.rect)?;
            Some(Rect::from_xywh_f32([
                (x - ox) / k,
                (y - oy) / k,
                w / k,
                h / k,
            ]))
        };
        let Some(from) = place(on) else {
            return self.let_go(s, tx);
        };
        let ports: Vec<(C::Key, Rect)> = (can_take.into_iter())
            .filter_map(|key| {
                let rect = place(&key)?;
                Some((key, rect))
            })
            .collect();
        let on = on.clone();
        let (_, model) = (self.lens.split)(s);
        let out = match grab {
            None => model.start((on, from), ports),
            Some([x, y]) => {
                let at = Point::new(f64::from((x - ox) / k), f64::from((y - oy) / k));
                let radius = self.radius / f64::from(k);
                model.start_drag((on, from), ports, at, radius)
            }
        };
        match out {
            Outcome::Ignored => self.let_go(s, tx),
            out => self.carry(s, out, tx),
        }
    }

    /// Lets go of the line open, if any.
    fn let_go(&self, s: &mut S, tx: &mut Tx) {
        let out = (self.lens.split)(s).1.let_go();
        self.carry(s, out, tx);
    }

    /// Drops from the line the ports the app no longer holds, and with `elements`, those the last
    /// frame didn't draw to take it.
    fn prune(&self, s: &mut S, elements: Option<&[ElementInfo]>, tx: &mut Tx) {
        let drawn = elements.map(drawn);
        let keys = self.keys;
        let (rows, model) = (self.lens.split)(s);
        let out = model.retain(|key| {
            let shown = (drawn.as_ref()).is_none_or(|d| {
                d.get(keys.row(key).as_str())
                    .is_some_and(|e| takes_a_line(e))
            });
            shown && rows.index_of(key).is_some()
        });
        self.carry(s, out, tx);
    }

    fn carry(&self, s: &mut S, out: Outcome<C::Key>, tx: &mut Tx) {
        let words = out.said().map(|message| self.words(s, &message));
        if let Outcome::Connect { from, to, .. } = out {
            let on_connect = self.on_connect.as_ref();
            if !on_connect.is_some_and(|f| f(s, from, to, tx)) {
                return;
            }
        }
        if let Some(words) = words.filter(|words| !words.is_empty()) {
            tx.announce(words, LiveRegion::Assertive);
        }
    }

    fn words(&self, s: &S, message: &Message<C::Key>) -> String {
        if let Some(words) = &self.message {
            return words(s, message);
        }
        let (rows, _) = (self.lens.read)(s);
        words(message, |key| match rows.index_of(key) {
            Some(i) => rows.label(i).into_owned(),
            None => key.to_string(),
        })
    }

    /// Whether Rune still takes the press for a click, which runs `on_press` on its release.
    fn within_click_slop(&self, d: &Drag) -> bool {
        match d.touch() {
            true => d.dx.hypot(d.dy) <= TOUCH_SLOP,
            false => d.dx.abs() <= self.click_slop && d.dy.abs() <= self.click_slop,
        }
    }
}

/// The elements drawn in the last frame, and not leaving it, by key.
fn drawn(elements: &[ElementInfo]) -> HashMap<&str, &ElementInfo> {
    (elements.iter())
        .filter(|e| !e.exiting)
        .filter_map(|e| Some((e.key.as_deref()?, e)))
        .collect()
}

/// Whether a port drawn can take a line: it isn't inert or disabled, and it takes focus.
fn takes_a_line(port: &ElementInfo) -> bool {
    !port.inert && !port.disabled && port.focusable
}

fn words<K>(message: &Message<K>, label: impl Fn(&K) -> String) -> String {
    match message {
        Message::Start { from } => format!(
            "Connecting from {}. Arrows choose a port, Enter connects, Escape cancels.",
            label(from)
        ),
        Message::Target { to, .. } => format!("To {}.", label(to)),
        Message::Connect { from, to } => format!("Connected {} to {}.", label(from), label(to)),
        _ => "Canceled.".to_owned(),
    }
}
