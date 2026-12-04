use std::fmt::Display;
use std::rc::Rc;

use rune::{El, Key, KeyEvent, LiveRegion, Tx, col, text};
use ui_behaviors::Toaster as Machine;
use ui_behaviors::toast::{Announcement, Config, Options, Pause, Priority, Reason, Tick, Toast};

use crate::keys::Keys;
use crate::layer::{Layer, Window, report_on_the_next_frame};
use crate::lens::Lens;

/// What the app stores for one toaster: the pure [`ui_behaviors::Toaster`], and where focus was
/// before it came into the toasts.
#[derive(Clone, Debug)]
pub struct ToasterState<K> {
    machine: Machine<K>,
    last_focused_outside: Option<String>,
    return_to: Option<String>,
    emptied: u64,
    closed_since_poll: bool,
    said: Option<Said>,
}

/// What the toaster read that Rune may not have published yet.
#[derive(Clone, Debug)]
struct Said {
    readings: Tick<()>,
    /// [`rune::commit_generation`] as the first of them was read.
    commits: u64,
}

impl<K: PartialEq> ToasterState<K> {
    /// No toasts, with `config`'s duration, room and expansion.
    pub fn new(config: Config) -> Self {
        ToasterState {
            machine: Machine::new(config),
            last_focused_outside: None,
            return_to: None,
            emptied: 0,
            closed_since_poll: false,
            said: None,
        }
    }

    /// The queue and its timers, for reading. Change them through the [`Toaster`] descriptor,
    /// which schedules the next wake.
    pub fn machine(&self) -> &Machine<K> {
        &self.machine
    }

    fn note_empty(&mut self) {
        if self.machine.toasts().is_empty() {
            self.emptied = self.emptied.wrapping_add(1);
        }
    }

    /// Reads `announce` after what this toaster read since Rune last published, as one reading
    /// joined as [`Tick::reading`] joins a batch: Rune's announcer keeps only the last reading
    /// it is given before it publishes. Rune publishes after a frame, and a frame reads what
    /// came due in its poll, before its view runs, so what was read before a commit began has
    /// been published, as has what was read before [`Toaster::poll`] last ended.
    fn say(&mut self, announce: Vec<Announcement>, tx: &mut Tx) {
        if announce.is_empty() {
            return;
        }
        let commits = rune::commit_generation();
        let said = match &mut self.said {
            Some(said) if said.commits == commits => said,
            said => said.insert(Said {
                readings: Tick {
                    closed: Vec::new(),
                    announce: Vec::new(),
                },
                commits,
            }),
        };
        said.readings.announce.extend(announce);
        if let Some(reading) = said.readings.reading() {
            let how = match reading.priority {
                Priority::Assertive => LiveRegion::Assertive,
                Priority::Polite => LiveRegion::Polite,
            };
            tx.announce(reading.words, how);
        }
    }
}

/// A shown toast, for the kit's renderer.
#[non_exhaustive]
pub struct ToastView<'a, K> {
    /// The toast: its title, description, kind and buttons.
    pub toast: &'a Toast<K>,
    /// Its place in the stack, 0 for the newest, in front.
    pub index: usize,
    /// Whether the stack lays its toasts out one above the other
    /// ([`ui_behaviors::Toaster::expanded`]).
    pub expanded: bool,
}

/// A toast's parts, each already keyed and wired, for the kit to place and style.
#[non_exhaustive]
pub struct ToastParts {
    /// The title as text. The toast is named by the same words.
    pub title: El,
    /// The description as text, when the toast has one. The toast is described by the same
    /// words.
    pub description: Option<El>,
    /// The action button, when the toast has an action.
    pub action: Option<El>,
    /// The close button, when the toast has a cancel label.
    pub close: Option<El>,
}

/// Which of a toast's buttons the kit draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ToastButton {
    /// The action, such as Undo.
    Action,
    /// The button that closes the toast, labelled by its cancel words.
    Close,
}

/// The toasts' region, for the kit's renderer.
#[non_exhaustive]
pub struct RegionView {
    /// How many toasts show.
    pub count: usize,
    /// Whether the stack lays its toasts out one above the other.
    pub expanded: bool,
}

type RenderRegion<S> = Rc<dyn Fn(&S, &RegionView) -> El>;
type RenderToast<S, K> = Rc<dyn for<'a> Fn(&S, &ToastView<'a, K>, ToastParts) -> El>;
type RenderButton<S> = Rc<dyn Fn(&S, ToastButton, &str) -> El>;
type OnAction<S, K> = Rc<dyn Fn(&mut S, &K, &mut Tx)>;
type OnDismiss<S, K> = Rc<dyn Fn(&mut S, K, Reason, &mut Tx)>;

/// The window's toasts: a region in a corner that shows the newest toasts of a
/// [`ToasterState`] the app stores, reads each one to a screen reader, and closes each on its
/// own after its lifetime. A cheap descriptor: build it where needed.
///
/// - The region is mounted at the page level of the window's [`Layer`] and `raise`d, so it
///   paints above the page and every popup, a modal dialog included. While it holds toasts it
///   is a `region` landmark named "Notifications" ([`Toaster::label`]), which Rune's F6 moves
///   focus to, and it names F6 as its keyboard shortcut. Empty, it has no role and no name.
/// - The toasts are a `list` of `listitem`s, newest first. Each toast takes focus, is named by
///   its title and described by its description, and holds its action and close buttons.
///   Escape on a dismissible toast closes it, a press on its close button closes it, and a press
///   on its action runs [`Toaster::on_action`] and closes it when the action dismisses. A
///   pointer, Space or Enter presses a button, as a button does in the APG's pattern, and Enter
///   on a focused toast button presses it ahead of the window's default button.
/// - Each toast is read once per version through [`Tx::announce`], which Rune keeps outside a
///   modal's reach, so a toast that shows while a modal dialog is open is read too. A batch with
///   both priorities is read as one assertive reading, assertive words first: a Rune window has
///   one announcer, and the last reading it is given before it publishes replaces the ones
///   before. For the same reason, what comes due between two publications is read as one
///   reading, in the order it came due, joined the same way.
/// - Rune tells the app nothing of when it publishes. A window publishes after each frame, at
///   the end of a turn of its event loop, and Rune runs a frame's poll before its view. So the
///   toaster starts a new reading after each [`Toaster::poll`] and once a commit has started
///   since the last reading began ([`rune::commit_generation`]), and what an update reads joins
///   what the next frame reads. Two cases read wrong. A turn that ends before the next frame
///   draws, such as an update that changes nothing or one whose frame waits for the display,
///   publishes the update's words, and the next frame reads them again. A commit in another
///   window of the thread between an update and this window's next frame drops the update's
///   words. An update reads anything only when it catches up on a reading that came due before
///   it, and a repeat was chosen over a lost reading.
/// - The timers stop while the pointer is over the region, while focus is in it, while the
///   window is inactive and while it is hidden. The app runs [`Toaster::poll`] from its `poll`.
/// - Each call, and each pause the pointer, focus or the window makes, catches up first through
///   [`ui_behaviors::Toaster::catch_up`]: [`Toaster::on_dismiss`] hears each toast whose time
///   ran out before the millisecond of the frame's clock, with [`Reason::Timeout`], and the
///   reader is told what came due by then, before the call makes its own change. So the app
///   hears every close in the order it happened, and never takes a toast it adds under the key
///   of one that just timed out for the one that closed. When a catch-up closes a toast, the
///   next [`Toaster::poll`] returns `true`, whatever the call returned.
/// - When a toast that has focus closes, focus goes to the next shown toast, else the one before
///   it, else back to the element that had focus as it came into the toasts, as in vercel. When
///   the last toasts close together, as [`Toaster::dismiss_all`] closes them, focus goes back
///   there too, even when new toasts show in the same update: each time the queue empties, the
///   list of toasts leaves and hands focus back, and the next toast shows in a new list. Rune
///   can give focus only to an element with a key, so when focus came from an element with no
///   key, or from nowhere, it goes where Rune sends the focus of any element that leaves: the
///   next control after the toasts in the window, else the one before them, the page's last.
/// - Rune tells the toasts that focus came in, not where from, so [`Toaster::poll`] notes the
///   element that has focus as each frame begins, and focus goes back to the one noted last.
///   When one frame's input moves focus twice and the second move brings it into the toasts,
///   such as Tab then F6 before the next frame, focus goes back to the element that had focus as
///   that frame began, not to the one it passed through, or where Rune sends it when that
///   element has no key.
///
/// While an `El::modal` dialog is open the toasts are inert: Rune's modal scope holds only the
/// dialog and what is anchored inside it, so no key or assistive action reaches a toast, and the
/// dialog hides them from assistive technology. A pointer press on a toast runs nothing on it.
/// A [`Dialog`](crate::Dialog) counts that press as one outside it, and closes as it does for any
/// such press. The timers run, since no hover or focus can pause them. Vercel's region stays
/// reachable over a modal dialog.
///
/// Rune's F6 cycles through the window's landmarks: from the toasts it goes on to the next
/// landmark, not back to where focus came from as vercel's F6 does, and Tab past the last toast
/// goes on in Tab order. Into the toasts, it comes back to the toast or button focused last
/// there while that still shows, else the newest toast. Vercel's F6 always moves to the newest.
///
/// Each call costs what its [`ui_behaviors::Toaster`] call costs, O(n) in the toasts queued.
/// [`Toaster::view`] builds one element for each shown toast and each of its parts.
pub struct Toaster<S, K> {
    wiring: Wiring<S, K>,
    label: String,
    region: RenderRegion<S>,
    toast: RenderToast<S, K>,
    button: RenderButton<S>,
}

struct Wiring<S, K> {
    keys: Keys,
    window: Window<S>,
    lens: Lens<S, (), ToasterState<K>>,
    on_action: Option<OnAction<S, K>>,
    on_dismiss: Option<OnDismiss<S, K>>,
}

impl<S, K> Clone for Wiring<S, K> {
    fn clone(&self) -> Self {
        Wiring {
            keys: self.keys,
            window: self.window,
            lens: self.lens,
            on_action: self.on_action.clone(),
            on_dismiss: self.on_dismiss.clone(),
        }
    }
}

impl<S: 'static, K> Toaster<S, K>
where
    K: PartialEq + Clone + Display + 'static,
{
    /// `scope` keys the region and prefixes every toast's key; unique in the window. The
    /// toaster's state lives in `lens`, and `window` gives it the window's focus.
    pub fn new(scope: &'static str, window: Window<S>, lens: Lens<S, (), ToasterState<K>>) -> Self {
        Toaster {
            wiring: Wiring {
                keys: Keys::new(scope),
                window,
                lens,
                on_action: None,
                on_dismiss: None,
            },
            label: "Notifications".into(),
            region: Rc::new(|_, _| col()),
            toast: Rc::new(|_, _, parts| {
                col()
                    .child(parts.title)
                    .children(parts.description)
                    .children(parts.action)
                    .children(parts.close)
            }),
            button: Rc::new(|_, _, label| text(label.to_owned())),
        }
    }

    /// The region's name, in the app's language. Default: "Notifications", as in vercel.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// The kit's region: where it sits in the window and how it lays out its toasts. The
    /// adapter adds the key, the role, the name, the handlers and the list of toasts. Default: a
    /// column.
    pub fn region(mut self, render: impl Fn(&S, &RegionView) -> El + 'static) -> Self {
        self.region = Rc::new(render);
        self
    }

    /// The kit's toast: a box that places `parts`. The adapter adds the key, the role, the name,
    /// the description, focus and the Escape handler to it. Default: the parts in a column.
    pub fn toast(
        mut self,
        render: impl for<'a> Fn(&S, &ToastView<'a, K>, ToastParts) -> El + 'static,
    ) -> Self {
        self.toast = Rc::new(render);
        self
    }

    /// The kit's look for a toast's button with its words. The adapter adds the key, the role,
    /// the name, focus and the press. Default: the words as text.
    pub fn button(mut self, render: impl Fn(&S, ToastButton, &str) -> El + 'static) -> Self {
        self.button = Rc::new(render);
        self
    }

    /// Runs when a toast's action is pressed, before the toast closes.
    pub fn on_action(mut self, f: impl Fn(&mut S, &K, &mut Tx) + 'static) -> Self {
        self.wiring.on_action = Some(Rc::new(f));
        self
    }

    /// Runs after a toast closes, with why: its time ran out, a button, Escape or the app.
    pub fn on_dismiss(mut self, f: impl Fn(&mut S, K, Reason, &mut Tx) + 'static) -> Self {
        self.wiring.on_dismiss = Some(Rc::new(f));
        self
    }

    /// Shows a toast keyed `key` in front, or updates the queued toast keyed `key`
    /// ([`ui_behaviors::Toaster::add`]).
    pub fn add(&self, s: &mut S, key: K, options: Options, tx: &mut Tx) {
        self.wiring
            .change(s, tx, |machine, now| machine.add(key, options, now));
    }

    /// Changes the queued toast keyed `key`. Returns `false` when it already closed
    /// ([`ui_behaviors::Toaster::update`]).
    pub fn update(&self, s: &mut S, key: &K, options: Options, tx: &mut Tx) -> bool {
        self.wiring
            .change(s, tx, |machine, now| machine.update(key, options, now))
    }

    /// Closes the toast keyed `key` as the app, and runs [`Toaster::on_dismiss`]. Returns
    /// whether it closed.
    pub fn dismiss(&self, s: &mut S, key: &K, tx: &mut Tx) -> bool {
        self.wiring.close(s, key, Reason::Programmatic, tx)
    }

    /// Closes every toast as the app, and runs [`Toaster::on_dismiss`] for each.
    pub fn dismiss_all(&self, s: &mut S, tx: &mut Tx) {
        let closed = self
            .wiring
            .change(s, tx, |machine, now| machine.dismiss_all(now));
        for key in closed {
            self.wiring.dismissed(s, key, Reason::Programmatic, tx);
        }
    }

    /// Call from the app's `poll` every frame, after [`Window::poll`]. It pauses the timers
    /// while the window is hidden or inactive, closes the toasts whose time ran out, reads what
    /// came due, and asks for the next wake. Returns whether a toast closed since the last poll,
    /// here or as a call caught up, even a call that returned `false`, as [`Toaster::update`]
    /// does for the toast that timed out. The app's `poll` returns it, so Rune shows the close.
    pub fn poll(&self, s: &mut S, now: f64, tx: &mut Tx) -> bool {
        let blurred = !(self.wiring.window.read)(s).window_focused();
        let keys = self.wiring.keys;
        let state = (self.wiring.lens.split)(s).1;
        hold(&mut state.machine, Pause::WindowBlur, blurred, now);
        hold(&mut state.machine, Pause::Hidden, !tx.window_visible(), now);
        let focused = tx.focused();
        if !focused.is_some_and(|key| in_toasts(keys, key)) {
            state.last_focused_outside = focused.map(str::to_owned);
        }
        let tick = state.machine.tick(now);
        state.note_empty();
        wake(&state.machine, tx);
        let closed = std::mem::take(&mut state.closed_since_poll) || !tick.closed.is_empty();
        self.wiring.tell(s, tick, tx);
        (self.wiring.lens.split)(s).1.said = None;
        closed
    }

    /// Puts the region into `layer`, which must be the page level: the region is a non-modal
    /// overlay of the window, raised over everything else.
    pub fn view(&self, s: &S, layer: &mut Layer<S>) {
        let state = (self.wiring.lens.read)(s).1;
        let machine = &state.machine;
        let keys = self.wiring.keys;
        let expanded = machine.expanded();
        let shown = machine.shown();
        let toasts = shown.iter().enumerate().map(|(index, toast)| {
            let view = ToastView {
                toast,
                index,
                expanded,
            };
            self.toast_element(s, state, &view)
        });
        let list = col()
            .key(keys.part("list"))
            .role("list")
            .children(toasts.collect::<Vec<_>>());
        let list = match &state.return_to {
            Some(origin) => list.focus_return(origin.clone()),
            None => list,
        };
        // Rune runs `focus_return` when its element leaves. Keyed anew each time the queue
        // empties, the list leaves with the toasts that emptied it, even when new ones show in
        // the same update.
        let list = col()
            .key(keys.part(&format!("lists/{}", state.emptied)))
            .child(list);
        let region_view = RegionView {
            count: shown.len(),
            expanded,
        };
        let region = (self.region)(s, &region_view)
            .key(keys.owner())
            .raise()
            .on_hover_change(self.wiring.pauser(Pause::Hover))
            .on_focus_within_change(self.wiring.focus_watch())
            .children((!shown.is_empty()).then_some(list));
        layer.overlay(match shown.is_empty() {
            true => region,
            false => region
                .role("region")
                .label(self.label.clone())
                .shortcut_hint("F6"),
        });
        let blurred = !layer.overlays(s).window_focused();
        if blurred != machine.paused_by(Pause::WindowBlur) {
            let wiring = self.wiring.clone();
            let name = if blurred { "blurred" } else { "focused" };
            layer.overlay(report_on_the_next_frame(
                keys.part(name),
                move |s: &mut S, tx: &mut Tx| wiring.follow_window(s, tx),
            ));
        }
    }

    fn toast_element(&self, s: &S, state: &ToasterState<K>, view: &ToastView<'_, K>) -> El {
        let toast = view.toast;
        let key = toast.key().clone();
        let at = toast_key(self.wiring.keys, &key);
        let title = text(toast.title().to_owned()).key(format!("{at}/title"));
        let description = toast
            .description()
            .map(|words| text(words.to_owned()).key(format!("{at}/description")));
        let action = toast.action().map(|action| {
            let wiring = self.wiring.clone();
            let (key, dismisses) = (key.clone(), action.dismisses);
            self.button_element(s, ToastButton::Action, &action.label, &at, "action")
                .on_press_tx(move |s: &mut S, tx: &mut Tx| {
                    if let Some(f) = &wiring.on_action {
                        f(s, &key, tx);
                    }
                    if dismisses {
                        wiring.close(s, &key, Reason::Action, tx);
                    }
                })
        });
        let close = toast.cancel().map(|label| {
            let wiring = self.wiring.clone();
            let key = key.clone();
            self.button_element(s, ToastButton::Close, label, &at, "close")
                .on_press_tx(move |s: &mut S, tx: &mut Tx| {
                    wiring.close(s, &key, Reason::Close, tx);
                })
        });
        let parts = ToastParts {
            title,
            description,
            action,
            close,
        };
        let wiring = self.wiring.clone();
        let escape_key = key.clone();
        let element = (self.toast)(s, view, parts)
            .key(at)
            .role("listitem")
            .label(toast.title().to_owned())
            .description(toast.description().unwrap_or_default().to_owned())
            .focusable(true)
            .on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                let plain = !(ev.mods.shift || ev.mods.ctrl || ev.mods.alt || ev.mods.cmd);
                ev.key == Key::Escape && plain && wiring.close(s, &escape_key, Reason::Escape, tx)
            });
        let next = state.machine.focus_after_close(&key);
        let target = match next {
            Some(next) => Some(toast_key(self.wiring.keys, next)),
            None => state.return_to.clone(),
        };
        match target {
            Some(target) => element.focus_return(target),
            None => element,
        }
    }

    fn button_element(&self, s: &S, part: ToastButton, label: &str, at: &str, name: &str) -> El {
        (self.button)(s, part, label)
            .key(format!("{at}/{name}"))
            .role("button")
            .label(label.to_owned())
            .focusable(true)
            .press_on_return()
    }
}

impl<S: 'static, K> Wiring<S, K>
where
    K: PartialEq + Clone + Display + 'static,
{
    /// Tells the app what came due before this frame, then makes `change` and asks for the next
    /// wake.
    fn change<T>(
        &self,
        s: &mut S,
        tx: &mut Tx,
        change: impl FnOnce(&mut Machine<K>, f64) -> T,
    ) -> T {
        let now = tx.clock();
        let state = (self.lens.split)(s).1;
        let caught_up = state.machine.catch_up(now);
        state.note_empty();
        state.closed_since_poll |= !caught_up.closed.is_empty();
        self.tell(s, caught_up, tx);
        let state = (self.lens.split)(s).1;
        let changed = change(&mut state.machine, now);
        state.note_empty();
        wake(&state.machine, tx);
        changed
    }

    fn tell(&self, s: &mut S, tick: Tick<K>, tx: &mut Tx) {
        (self.lens.split)(s).1.say(tick.announce, tx);
        for key in tick.closed {
            self.dismissed(s, key, Reason::Timeout, tx);
        }
    }

    fn close(&self, s: &mut S, key: &K, reason: Reason, tx: &mut Tx) -> bool {
        let closed = self.change(s, tx, |machine, now| machine.dismiss(key, reason, now));
        if closed {
            self.dismissed(s, key.clone(), reason, tx);
        }
        closed
    }

    fn dismissed(&self, s: &mut S, key: K, reason: Reason, tx: &mut Tx) {
        if let Some(f) = &self.on_dismiss {
            f(s, key, reason, tx);
        }
    }

    fn pauser(&self, reason: Pause) -> impl Fn(&mut S, bool, &mut Tx) + 'static {
        let wiring = self.clone();
        move |s: &mut S, on: bool, tx: &mut Tx| {
            wiring.change(s, tx, |machine, now| hold(machine, reason, on, now));
        }
    }

    fn focus_watch(&self) -> impl Fn(&mut S, bool, &mut Tx) + 'static {
        let pause = self.pauser(Pause::Focus);
        let lens = self.lens;
        move |s: &mut S, inside: bool, tx: &mut Tx| {
            let state = (lens.split)(s).1;
            let from = state.last_focused_outside.as_deref();
            let keyed = from.filter(|key| !crate::keys::is_unkeyed(key));
            state.return_to = keyed.filter(|_| inside).map(str::to_owned);
            pause(s, inside, tx);
        }
    }

    fn follow_window(&self, s: &mut S, tx: &mut Tx) {
        let blurred = !(self.window.read)(s).window_focused();
        self.change(s, tx, |machine, now| {
            hold(machine, Pause::WindowBlur, blurred, now)
        });
    }
}

fn toast_key(keys: Keys, key: &impl Display) -> String {
    keys.part(&format!("toast/{key}"))
}

fn in_toasts(keys: Keys, focused: &str) -> bool {
    focused
        .strip_prefix(keys.owner())
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

fn hold<K: PartialEq>(machine: &mut Machine<K>, reason: Pause, on: bool, now: f64) {
    match (on, machine.paused_by(reason)) {
        (true, false) => machine.pause(reason, now),
        (false, true) => machine.resume(reason, now),
        _ => {}
    }
}

fn wake<K: PartialEq>(machine: &Machine<K>, tx: &mut Tx) {
    if let Some(due) = machine.next_wake() {
        tx.wake_at(due);
    }
}
