use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};

use rune::{Cx, El, Key, KeyEvent, ScrollPos, ScrollSource, ScrollSpec, Tx, WheelEvent, col};
use ui_behaviors::stick_to_bottom::{Intent, Metrics, Options, Outcome, Scroll, Status};

use crate::keys::Keys;
use crate::lens::Lens;

/// A log's state, stored by the app: the pure [`ui_behaviors::StickToBottom`] and what the
/// adapter last measured of its scroller. Drive it through [`StickToBottom`]. It is `Send` and
/// `Sync`, so a host may prepare it on another thread and hand it to Rune's `AppHandle::update`.
#[derive(Debug)]
pub struct StickToBottomState {
    log: ui_behaviors::StickToBottom,
    viewport: Option<[f32; 4]>,
    content: Option<[f32; 4]>,
    last: Option<Metrics>,
    observed: Shared,
}

/// The [`Observed`] the state shares with Rune's observer, as a clone of it does. Rune runs both
/// on its UI thread, so a `Cell` would do, but a `Mutex` keeps the state `Send` and `Sync`.
#[derive(Clone, Debug, Default)]
struct Shared(Arc<Mutex<Observed>>);

impl Shared {
    fn get(&self) -> Observed {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn set(&self, observed: Observed) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = observed;
    }
}

/// What Rune's scroll observer on the log told since the last layout report. Its callback can't
/// reach the app's state, so it writes here, and the next report reads it.
#[derive(Clone, Copy, Debug, Default)]
struct Observed {
    /// The log's own scroll offset, in points: an ancestor's scroll leaves it alone.
    offset: Option<f32>,
    /// Rune said a hand moved it last.
    by_hand: bool,
    /// The clock, in seconds on `Tx::clock`, of the frame in which a key that may scroll the log
    /// up last reached it.
    key_at: Option<f64>,
    /// Rune told a hand's move up in the frame of such a key.
    key_scrolled_up: bool,
}

impl Observed {
    /// Rune's source for a key, a wheel, a pan, a drag and their momentum is a hand's. For its
    /// anchor, a clamp, a followed end and every scroll an app asks for, it is `Programmatic`.
    /// `now` is the clock of the frame Rune tells, from `rune::scroll_watch_state`: a key's
    /// handler sees the same clock, so a key counts only in its own frame.
    fn told(&mut self, at: ScrollPos, now: f64) {
        let offset = at.offset[1];
        let moved = self.offset.map_or(0.0, |old| offset - old);
        if moved != 0.0 {
            self.by_hand = matches!(
                at.source,
                ScrollSource::Direct | ScrollSource::Momentum | ScrollSource::EdgeReturn
            );
            self.key_scrolled_up |= self.key_at == Some(now) && self.by_hand && moved < 0.0;
        }
        self.key_at = None;
        self.offset = Some(offset);
    }
}

/// A clone keeps its own copy of what Rune's observer told, so a view built from it never writes
/// to the original's.
impl Clone for StickToBottomState {
    fn clone(&self) -> Self {
        StickToBottomState {
            log: self.log.clone(),
            viewport: self.viewport,
            content: self.content,
            last: self.last,
            observed: Shared(Arc::new(Mutex::new(self.observed.get()))),
        }
    }
}

impl StickToBottomState {
    /// A log not yet laid out, following as `options` says.
    pub fn new(options: Options) -> Self {
        StickToBottomState {
            log: ui_behaviors::StickToBottom::new(options),
            viewport: None,
            content: None,
            last: None,
            observed: Shared::default(),
        }
    }

    /// Where the log stands now.
    pub fn status(&self) -> Status {
        self.log.status()
    }

    fn measure(&self) -> Option<Metrics> {
        let ([_, top, _, height], [_, content_top, _, content]) = (self.viewport?, self.content?);
        Some(Metrics {
            offset: f64::from(top - content_top),
            content: f64::from(content),
            viewport: f64::from(height),
        })
    }

    /// Rune reports the log before its content in a frame, and the content not at all when it
    /// stays put in the window, so the content's last rect may be stale here: the log's own
    /// offset, as Rune's observer told it in the frame laid out, places it.
    fn log_laid_out(&mut self, rect: [f32; 4]) {
        if let (Some(offset), Some(content)) = (self.observed.get().offset, self.content.as_mut()) {
            content[1] = rect[1] - offset;
        }
        self.viewport = Some(rect);
    }

    fn take_observed(&self) -> Observed {
        let observed = self.observed.get();
        self.observed.set(Observed {
            offset: observed.offset,
            ..Observed::default()
        });
        observed
    }

    fn report(&mut self, by_hand: bool) -> Outcome {
        let Some(now) = self.measure() else {
            return NOTHING;
        };
        let out = match self.last {
            None => self.log.connect(now),
            Some(last) if last.content != now.content || last.viewport != now.viewport => {
                self.log.resized(now, now.offset - last.offset)
            }
            Some(last) if last.offset != now.offset => {
                if by_hand {
                    self.log.intent(Intent::Touch);
                }
                self.log.scrolled(now)
            }
            Some(_) => NOTHING,
        };
        self.last = Some(now);
        out
    }
}

impl Default for StickToBottomState {
    fn default() -> Self {
        StickToBottomState::new(Options::default())
    }
}

const NOTHING: Outcome = Outcome {
    scroll: None,
    changed: false,
};

/// What the kit's jump button paints.
#[non_exhaustive]
pub struct JumpView<'a> {
    /// Its label. The adapter already sets it as the button's accessible name.
    pub label: &'a str,
    /// Content arrived below while the log didn't follow, as vercel's `data-unseen`.
    pub unseen: bool,
}

/// A log's two parts, each already wired, for the kit to place and style.
#[non_exhaustive]
pub struct StickToBottomParts {
    /// The scroller: the kit's host, a `log` with its name, a Tab stop, holding the content.
    pub log: El,
    /// The jump button, while the log neither follows nor shows its end. `None` otherwise: a
    /// hidden button isn't mounted, as vercel's is `hidden`.
    pub jump: Option<El>,
}

type JumpRender<S> = Rc<dyn for<'a> Fn(&S, &JumpView<'a>) -> El>;
type OnChange<S> = Rc<dyn Fn(&mut S, Status, &mut Tx)>;

/// A log in the app's root state `S` that stays scrolled to its end as its content grows, its
/// state a [`StickToBottomState`] the app stores. A cheap descriptor: build it where needed, in
/// `view` and in a handler that calls [`StickToBottom::scroll_to_bottom`],
/// [`StickToBottom::release`] or [`StickToBottom::prepend`].
///
/// The log is the kit's host element made a vertical Rune scroll viewport. It reads as a `log`,
/// which Rune reads as a polite live region, with the app's name, and it is a Tab stop, as
/// vercel's example gives its log `role="log"`, `tabindex="0"` and an `aria-label`, so a screen
/// reader reads the rows the content gains, and the keyboard scrolls it. While the log follows,
/// it is a `stick_bottom` viewport, and Rune keeps its end in view as the content grows. Rows
/// added above or removed above keep the rows in view still through Rune's `El::scroll_anchor`.
/// Every change inside the content lands at once (`El::instant_changes`), as in a browser, so
/// the rows in view move once, by the whole height that changed.
///
/// The adapter measures the scroller from Rune's layout reports of the log and of a wrapper it
/// puts around the content, and from Rune's scroll observer on the log, which tells the log's
/// own offset and what moved it, and feeds them to the pure machine. A report where the
/// content's or the log's height changed is a resize, and the offset's change in it is how far
/// Rune's anchor moved the rows in view. A report where only the offset changed is a scroll,
/// the user's when Rune says a hand moved it, even onto an offset the machine asked for. The log
/// moving in the window, as an ancestor's scroll moves it, changes neither. A wheel turned up
/// over the log lets go before its scroll lands. A key lets go when Rune's observer finds a hand
/// moved the log up in the frame of the key, in the report of that move before the machine
/// reads it. A later frame's scroll is judged on its own. A key a control inside the log takes
/// never reaches it.
///
/// The adapter takes the host's scroll, layout, wheel and key handlers, and its key, role,
/// name and focus. It chains its scroll observer after any `on_scroll_offset` the host already
/// has, through `El::chain_scroll_offset`, an API Rune hides from its docs: an
/// `on_scroll_offset` set on the returned log replaces the adapter's. The observer reads the
/// frame's clock from `rune::scroll_watch_state`, which Rune hides too. Give the host no padding:
/// the adapter reads the offset as the content wrapper's distance above the host's top. Pad the
/// content instead.
///
/// Where this differs from vercel's `createStickToBottom` with its build log and chat
/// examples, besides what [the machine's docs](ui_behaviors::stick_to_bottom) say:
///
/// - Rune's `El::scroll_anchor` holds only while the log is scrolled off its very top. So rows
///   added above there push the rows in view down and, while the log doesn't follow, count as
///   unseen. Call [`StickToBottom::prepend`] before adding them to keep the view, as vercel
///   still allows.
/// - Rune hands a one-finger touch pan to the scroller without offering it to a handler, so a
///   touch lets go when its scroll lands, as any scroll up does. It never makes a scroll the
///   machine asked for read as the user's. A two-finger touch pan reaches only the wheel
///   handler and scrolls nothing, so it lets go of nothing.
/// - Rune scrolls the log up by Up and Shift+Space while the log itself has focus, by Page Up
///   and Home when the log is the nearest scroller around focus, and by no key with Command,
///   Option or Control held. A key lets go only when Rune scrolls the log by it, where vercel
///   lets go on any Up, Page Up or Home that reaches the log. In a frame that takes a resting
///   timer's poll as its own, Rune hands a key's handler the poll's earlier clock, so a key
///   there doesn't let go, and its scroll counts as a hand's, as a pan's does.
/// - The jump button unmounts once pressed, and focus on it goes back to the log. Vercel hides
///   it, and the browser drops focus to the page.
/// - A frame in which the content's height and the offset both change counts as a resize, so
///   a scroll of the user's in that frame counts as rows moving above.
/// - While the log doesn't follow, a line removed above and a line of the same height added
///   below in one frame leave the content's height alone and move it as a scroll up would.
///   Rune's observer says its anchor made that move as it says a scroll the machine or the app
///   asked for did, so the adapter reads it as a scroll, and the new line isn't marked unseen.
///   Vercel marks it.
pub struct StickToBottom<S> {
    keys: Keys,
    lens: Lens<S, (), StickToBottomState>,
    change: Option<OnChange<S>>,
    jump: JumpRender<S>,
}

impl<S: 'static> StickToBottom<S> {
    /// `scope` keys the log; its content wrapper and jump button take keys under it. Unique in
    /// the window.
    pub fn new(scope: &'static str, lens: Lens<S, (), StickToBottomState>) -> Self {
        StickToBottom {
            keys: Keys::new(scope),
            lens,
            change: None,
            jump: Rc::new(|_, view| rune::text(view.label.to_string())),
        }
    }

    /// The kit's visuals for the jump button: its label and any mark for
    /// [`JumpView::unseen`]. Default: the label as text.
    pub fn jump(mut self, render: impl Fn(&S, &JumpView<'_>) -> El + 'static) -> Self {
        self.jump = Rc::new(render);
        self
    }

    /// Called with the log's new status each time it changes, as vercel's `onChange`: once per
    /// report, key, wheel or call that changes it.
    pub fn on_change(mut self, change: impl Fn(&mut S, Status, &mut Tx) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }

    /// The log and its jump button. `host` is the kit's sized container, `content` the rows,
    /// `name` the log's accessible name and `jump` the jump button's, such as "Jump to latest".
    /// `cx` pins `S` to the view's root state.
    pub fn view(
        &self,
        s: &S,
        _cx: &Cx<S>,
        host: El,
        content: El,
        name: &str,
        jump: &str,
    ) -> StickToBottomParts {
        let status = (self.lens.read)(s).1.status();
        let content = col()
            .key(self.keys.part("content"))
            .w_full()
            .instant_changes()
            .on_layout_tx({
                let wiring = self.wiring();
                move |s: &mut S, rect, tx: &mut Tx| {
                    (wiring.lens.split)(s).1.content = Some(rect);
                    wiring.report(s, tx);
                }
            })
            .child(content);
        let log = host
            .key(self.keys.owner())
            .role("log")
            .label(name)
            .focusable(true)
            .scroll(ScrollSpec {
                stick_bottom: status.following,
            })
            .scroll_anchor()
            .on_layout_tx({
                let wiring = self.wiring();
                move |s: &mut S, rect, tx: &mut Tx| {
                    (wiring.lens.split)(s).1.log_laid_out(rect);
                    wiring.report(s, tx);
                }
            })
            .on_wheel({
                let wiring = self.wiring();
                move |s: &mut S, ev: WheelEvent, tx: &mut Tx| {
                    if ev.dy > 0.0 && !ev.touch {
                        let out = (wiring.lens.split)(s).1.log.intent(Intent::Up);
                        wiring.carry_out(s, out, tx);
                    }
                    false
                }
            })
            .on_key({
                let lens = self.lens;
                move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                    if scrolls_up_by(ev) {
                        let observed = &(lens.split)(s).1.observed;
                        observed.set(Observed {
                            key_at: Some(tx.clock()),
                            ..observed.get()
                        });
                    }
                    false
                }
            })
            .chain_scroll_offset({
                let observed = (self.lens.read)(s).1.observed.clone();
                move |at: ScrollPos| {
                    let mut now = observed.get();
                    now.told(at, rune::scroll_watch_state().2);
                    observed.set(now);
                }
            })
            .child(content);
        let jump = (!status.following && !status.at_bottom).then(|| {
            let view = JumpView {
                label: jump,
                unseen: status.unseen,
            };
            let wiring = self.wiring();
            (self.jump)(s, &view)
                .key(self.keys.part("jump"))
                .role("button")
                .label(jump)
                .focusable(true)
                .press_on_return()
                .focus_return(self.keys.owner())
                .on_press_tx(move |s: &mut S, tx: &mut Tx| wiring.scroll_to_bottom(s, tx))
        });
        StickToBottomParts { log, jump }
    }

    /// Follows again and glides to the end, as the jump button does.
    pub fn scroll_to_bottom(&self, s: &mut S, tx: &mut Tx) {
        self.wiring().scroll_to_bottom(s, tx);
    }

    /// Stops following where the log is, as if the reader scrolled up.
    pub fn release(&self, s: &mut S, tx: &mut Tx) {
        let wiring = self.wiring();
        let out = (self.lens.split)(s).1.log.release();
        wiring.unpin(s, tx);
        wiring.carry_out(s, out, tx);
    }

    /// Keeps the distance from the end through the next change of the content's height. Call
    /// it right before or right after adding rows above, to keep the view where Rune doesn't
    /// anchor: at the log's very top, or for one block that grows at its top.
    pub fn prepend(&self, s: &mut S) {
        (self.lens.split)(s).1.log.prepend();
    }

    fn wiring(&self) -> Wiring<S> {
        Wiring {
            keys: self.keys,
            lens: self.lens,
            change: self.change.clone(),
        }
    }
}

fn scrolls_up_by(ev: &KeyEvent) -> bool {
    if ev.mods.cmd || ev.mods.alt || ev.mods.ctrl {
        return false;
    }
    match &ev.key {
        Key::Up => !ev.mods.shift,
        Key::PageUp | Key::Home => true,
        Key::Text(text) => text == " " && ev.mods.shift,
        _ => false,
    }
}

struct Wiring<S> {
    keys: Keys,
    lens: Lens<S, (), StickToBottomState>,
    change: Option<OnChange<S>>,
}

impl<S: 'static> Wiring<S> {
    fn report(&self, s: &mut S, tx: &mut Tx) {
        let state = (self.lens.split)(s).1;
        let observed = state.take_observed();
        let intent = match observed.key_scrolled_up {
            true => state.log.intent(Intent::Up),
            false => NOTHING,
        };
        self.carry_out(s, intent, tx);
        let out = (self.lens.split)(s).1.report(observed.by_hand);
        if intent == NOTHING && out == NOTHING {
            tx.live_only();
        }
        self.carry_out(s, out, tx);
    }

    fn unpin(&self, s: &mut S, tx: &mut Tx) {
        if let Some(at) = (self.lens.read)(s).1.last {
            tx.scroll_to_y(self.keys.owner(), at.offset as f32);
        }
    }

    fn scroll_to_bottom(&self, s: &mut S, tx: &mut Tx) {
        let out = (self.lens.split)(s).1.log.scroll_to_bottom(true);
        self.carry_out(s, out, tx);
    }

    fn carry_out(&self, s: &mut S, out: Outcome, tx: &mut Tx) {
        let log = self.keys.owner();
        match out.scroll {
            Some(Scroll::End { smooth: true }) => tx.scroll_to_bottom(log),
            Some(Scroll::End { smooth: false }) => tx.scroll_to_bottom_instant(log),
            Some(Scroll::To(offset)) => tx.scroll_to_y(log, offset as f32),
            None => {}
        }
        if out.changed
            && let Some(change) = &self.change
        {
            let status = (self.lens.read)(s).1.status();
            change(s, status, tx);
        }
    }
}
