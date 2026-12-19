//! Carousel: slides shown a page at a time, moved by scrolling, by Previous and Next, by one
//! indicator per page, or by keys.
//!
//! The renderer scrolls and snaps, and [`Carousel`] knows which page the slides are on. A page
//! is a run of slides named by its first one. The state keeps that slide's key, never a page
//! number, so a carousel stays with its slides when the app adds or removes others. Every row of
//! the [`Collection`] is a slide, disabled or not, so it holds no group header or separator.
//!
//! The host sends each press, indicator and key to [`Carousel::go`] and scrolls to the slide it
//! names. It calls [`Carousel::grabbed`] when the user starts to scroll by themselves, and
//! [`Carousel::rested`] when the renderer says which slide came to rest.
//!
//! # Rotation
//!
//! A carousel made with [`Carousel::rotating`] also turns by itself. Each page shows for an
//! interval, and after the last page comes the first, whatever the [`Edge`]. While the pointer is
//! over it, its window is hidden or it is off screen, the host pauses it with
//! [`Carousel::pause`], and the page keeps the time it has left. It stops for good when the user
//! changes the page, until [`Carousel::set_playing`] starts it again. The host also stops it when
//! keyboard focus comes into the carousel, and starts it stopped for a user who asked for less
//! motion.
//!
//! The host calls [`Carousel::tick`] at [`Carousel::next_wake`], and scrolls to the slide it
//! names. Every `now` the carousel is given comes from one clock that never runs backward, such
//! as a renderer's frame clock. A page counts its time left from the last `now`, and keeps no
//! more than a whole interval of it, so a clock set back can hold a page that long at most.
//!
//! ```
//! # use std::num::NonZeroUsize;
//! # use std::time::Duration;
//! # use ui_behaviors::carousel::{Pause, Reason};
//! # use ui_behaviors::{Carousel, Edge, Item};
//! # struct Photo(&'static str);
//! # impl Item for Photo {
//! #     type Key = &'static str;
//! #     fn key(&self) -> &'static str { self.0 }
//! #     fn label(&self) -> &str { self.0 }
//! # }
//! let photos = Vec::from(["Lake", "Peak", "Shore"].map(Photo));
//! let one = NonZeroUsize::MIN;
//! let mut carousel = Carousel::new(one, Edge::Clamp).rotating(Duration::from_secs(5));
//! carousel.resume(Pause::Offscreen, 10.0); // it came on screen
//! assert_eq!(carousel.next_wake(), Some(15.0));
//! let turned = carousel.tick(&photos, 15.0).unwrap();
//! assert_eq!((turned.scroll_to, turned.reason), (Some("Peak"), Reason::Rotation));
//!
//! // The pointer rests on it for a minute, and the page keeps its last 3 seconds.
//! carousel.pause(Pause::Hover, 17.0);
//! assert_eq!(carousel.next_wake(), None);
//! carousel.resume(Pause::Hover, 77.0);
//! assert_eq!(carousel.next_wake(), Some(80.0));
//!
//! // A press on Next turns the page and stops the rotation.
//! let _ = carousel.go(&photos, 2, Reason::Next, 78.0);
//! assert!(!carousel.playing());
//! ```
//!
//! # Example
//!
//! ```
//! use std::num::NonZeroUsize;
//! use ui_behaviors::carousel::Reason;
//! use ui_behaviors::{Carousel, Edge, Item, Step};
//!
//! struct Photo(&'static str);
//!
//! impl Item for Photo {
//!     type Key = &'static str;
//!     fn key(&self) -> &'static str {
//!         self.0
//!     }
//!     fn label(&self) -> &str {
//!         self.0
//!     }
//! }
//!
//! let photos = Vec::from(["Lake", "Peak", "Shore", "Dune", "Cliff", "Cave", "Fjord"].map(Photo));
//! let three = NonZeroUsize::new(3).unwrap();
//! let mut carousel = Carousel::new(three, Edge::Clamp);
//! assert_eq!(carousel.page(&photos), Some(0));
//! assert_eq!(carousel.page_count(&photos), 3);
//! assert_eq!(carousel.step_target(&photos, Step::Previous), None, "Previous is disabled");
//!
//! // A press on Next: the host scrolls the first slide of the next page in.
//! let next = carousel.step_target(&photos, Step::Next).unwrap();
//! let moved = carousel.go(&photos, next, Reason::Next, 0.0).unwrap();
//! assert_eq!((moved.page, moved.scroll_to), (1, Some("Dune")));
//!
//! // The user swipes on, and the slides rest on the last page, which shows the last three.
//! carousel.grabbed(&photos, 0.1);
//! let moved = carousel.rested(&photos, &"Fjord", 0.6).unwrap();
//! assert_eq!((moved.page, moved.scroll_to), (2, None));
//! assert_eq!(carousel.shown(&photos), 4..7);
//! ```
//!
//! # Where this differs from vercel-labs/ui
//!
//! - There is no endless loop. With [`Edge::Wrap`], Next on the last page goes back to the first
//!   one, through the slides between them, and Previous on the first page goes to the last.
//!   vercel moves slides to the other end, so its loop has no seam unless the slides are too few.
//! - Pages come from the count of slides, `per_page` to each. vercel can also measure slides of
//!   any width and put on a page as many as fit (`slidesPerPage: "auto"`).
//! - `per_page` stays as the carousel was made. vercel's can change with the window.
//! - Pages count from 0. vercel counts them from 1.
//! - The app hears of a page change and can't cancel it.
//! - A page that doesn't exist is refused. vercel takes the nearest one.
//! - Rotation pauses for the three reasons of [`Pause`]. vercel also pauses it while a finger or
//!   a mouse holds the slides. Here [`Carousel::grabbed`] gives the page its full time again.
//! - A rotating carousel plays from the start unless the host stops it. vercel takes
//!   `defaultPlaying`.
//! - The app reads [`Carousel::playing`]. vercel calls it back with the reason rotation stopped,
//!   and tells a progress bar whether it is paused.
//! - Left out: mouse dragging, `dragFree` and `skipSnaps`, which let the slides rest
//!   between pages or pass several in one swipe, `disabled`, and the progress through the slides.

use std::fmt::Debug;
use std::hash::Hash;
use std::num::NonZeroUsize;
use std::ops::Range;
use std::time::Duration;

use crate::nav::Disabled;
use crate::{Collection, Cursor, Edge, Step};

/// What changed a carousel's page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Reason {
    /// A press on Previous.
    Previous,
    /// A press on Next.
    Next,
    /// A page's indicator.
    Indicator,
    /// A key: an arrow, Home or End, or Page Up or Page Down in a vertical carousel.
    Keys,
    /// The user scrolled: a swipe, a wheel or a trackpad.
    Scroll,
    /// The app.
    App,
    /// The carousel turned by itself.
    Rotation,
}

impl Reason {
    fn by_user(self) -> bool {
        !matches!(self, Reason::App | Reason::Rotation)
    }
}

/// Why a rotating carousel waits. Each reason holds until it is cleared, whatever the others do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Pause {
    /// The pointer is over the carousel.
    Hover,
    /// The window is hidden or minimized.
    Hidden,
    /// The carousel is scrolled out of view, or isn't drawn.
    Offscreen,
}

impl Pause {
    const fn bit(self) -> u8 {
        match self {
            Pause::Hover => 1,
            Pause::Hidden => 2,
            Pause::Offscreen => 4,
        }
    }
}

/// The page changed.
#[must_use = "scroll to the slide and tell the app"]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moved<K> {
    /// The page the carousel is on now, from 0.
    pub page: usize,
    /// Scroll this slide, the page's first, to where pages rest. `None` when the slides moved
    /// first.
    pub scroll_to: Option<K>,
    /// What changed it.
    pub reason: Reason,
}

/// Where the slides are. The page is `heading`'s, else `rested`'s, else the first.
///
/// Two keys and not one, because a renderer says where the slides rest only when that differs
/// from what it said last. Go on from page 1, swipe back before the glide ends, and the slides
/// rest on page 1 again with nothing said. One key would stay on page 2.
#[derive(Clone, Debug)]
struct Place<K> {
    /// Where the renderer last said the slides rest.
    rested: Option<Cursor<K>>,
    /// Where [`Carousel::go`] sent them, until they rest or the user takes the scroll over.
    heading: Option<Cursor<K>>,
}

/// How long the page still shows.
#[derive(Clone, Copy, Debug)]
enum Timer {
    /// Until something else turns it.
    Stopped,
    /// `left` seconds more, once nothing pauses it.
    Held { left: f64 },
    /// Until `due`, on the host's clock. Nothing pauses it.
    Running { due: f64 },
}

#[derive(Clone, Debug)]
struct Rotation {
    interval: Duration,
    /// The [`Pause::bit`]s that hold now.
    pauses: u8,
    timer: Timer,
}

impl Rotation {
    fn give(&mut self, left: f64, now: f64) {
        self.timer = if self.pauses == 0 {
            Timer::Running { due: now + left }
        } else {
            Timer::Held { left }
        };
    }

    /// Gives the page its full time, if the carousel plays.
    fn restart(&mut self, now: f64) {
        if !matches!(self.timer, Timer::Stopped) {
            self.give(self.interval.as_secs_f64(), now);
        }
    }

    fn hold(&mut self, pauses: u8, now: f64) {
        if self.pauses == pauses {
            return;
        }
        self.pauses = pauses;
        match self.timer {
            Timer::Stopped => {}
            Timer::Held { left } => self.give(left, now),
            Timer::Running { due } => self.give((due - now).clamp(0.0, self.seconds()), now),
        }
    }

    fn seconds(&self) -> f64 {
        self.interval.as_secs_f64()
    }
}

/// A carousel's behavior state: which page its slides are on. It stores keys, never rows: every
/// method takes the slides as they are now.
///
/// When the app removes the slide the page is named by, the carousel goes on from the slide that
/// took its place, until the renderer says where the slides came to rest.
#[derive(Clone, Debug)]
pub struct Carousel<K> {
    place: Place<K>,
    per_page: NonZeroUsize,
    edge: Edge,
    /// `None` in a carousel that only its user and the app turn.
    rotation: Option<Rotation>,
}

impl<K: Clone + Eq + Hash + Debug> Carousel<K> {
    /// A carousel on its first page, with `per_page` slides to a page. `edge` says what Previous
    /// does on the first page and Next on the last: with [`Edge::Clamp`] they go nowhere, and
    /// with [`Edge::Wrap`] they go to the other end.
    ///
    /// To open on another page, call [`Carousel::go`] before the slides are first drawn, and
    /// draw them at [`Carousel::page`].
    pub fn new(per_page: NonZeroUsize, edge: Edge) -> Self {
        Carousel {
            place: Place {
                rested: None,
                heading: None,
            },
            per_page,
            edge,
            rotation: None,
        }
    }

    /// The carousel also turns by itself, and shows each page for `interval`. It plays, and waits
    /// for [`Pause::Offscreen`] to be cleared: call [`Carousel::resume`] when the slides first
    /// come on screen.
    ///
    /// On a carousel that rotates already, it changes the interval only: what pauses it, whether
    /// it plays and the time the page has left stay, and the next page gets the new interval. So
    /// change the interval of a carousel on screen this way, on the model it has. A new model
    /// waits for the host to clear [`Pause::Offscreen`] again.
    ///
    /// A zero interval leaves the carousel as it was: no page can show for no time, so one that
    /// rotated already keeps its interval, and one that didn't still doesn't.
    pub fn rotating(self, interval: Duration) -> Self {
        if interval.is_zero() {
            return self;
        }
        let rotation = match self.rotation {
            Some(rotation) => Rotation {
                interval,
                ..rotation
            },
            None => Rotation {
                interval,
                pauses: Pause::Offscreen.bit(),
                timer: Timer::Held {
                    left: interval.as_secs_f64(),
                },
            },
        };
        Carousel {
            rotation: Some(rotation),
            ..self
        }
    }

    /// How many slides a page shows.
    pub fn per_page(&self) -> NonZeroUsize {
        self.per_page
    }

    /// The page the carousel is on, from 0: the one it is going to, while it glides there.
    /// `None` with no slides.
    pub fn page<C: Collection<Key = K> + ?Sized>(&self, slides: &C) -> Option<usize> {
        let first = (!slides.is_empty()).then_some(0);
        let at = self.place.heading.as_ref().or(self.place.rested.as_ref());
        at.and_then(|at| at.index_in(slides, Disabled::Focus))
            .or(first)
            .map(|slide| slide / self.per_page)
    }

    /// How many pages the slides make. The last page may have fewer slides of its own than the
    /// others.
    pub fn page_count<C: Collection<Key = K> + ?Sized>(&self, slides: &C) -> usize {
        slides.len().div_ceil(self.per_page.get())
    }

    /// The slides in view on the page the carousel is on. The last page scrolls no further than
    /// the last slide, so it is full: seven slides, three to a page, show the last three there,
    /// two of them from the page before. Empty with no slides.
    pub fn shown<C: Collection<Key = K> + ?Sized>(&self, slides: &C) -> Range<usize> {
        let (len, per_page) = (slides.len(), self.per_page.get());
        let first = self.page(slides).unwrap_or(0) * per_page;
        let start = first.min(len.saturating_sub(per_page));
        start..(start + per_page).min(len)
    }

    /// The page `step` goes to from here, or `None` when it goes nowhere. Draw Previous and Next
    /// disabled then.
    pub fn step_target<C: Collection<Key = K> + ?Sized>(
        &self,
        slides: &C,
        step: Step,
    ) -> Option<usize> {
        let page = self.page(slides)?;
        let last = self.page_count(slides) - 1;
        let to = match (step, self.edge) {
            (Step::First, _) => 0,
            (Step::Last, _) => last,
            (Step::Previous, Edge::Wrap) if page == 0 => last,
            (Step::Next, Edge::Wrap) if page == last => 0,
            (Step::Previous, _) => page.saturating_sub(1),
            (Step::Next, _) => (page + 1).min(last),
        };
        (to != page).then_some(to)
    }

    /// How long a rotating carousel shows each page. `None` when it doesn't turn by itself, even
    /// after [`Carousel::set_playing`].
    pub fn interval(&self) -> Option<Duration> {
        self.rotation.as_ref().map(|rotation| rotation.interval)
    }

    /// Whether the carousel turns by itself: not whether it waits for a [`Pause`], but whether it
    /// goes on once nothing pauses it. Draw the button that stops and starts it by this.
    pub fn playing(&self) -> bool {
        (self.rotation.as_ref()).is_some_and(|rotation| !matches!(rotation.timer, Timer::Stopped))
    }

    /// Starts or stops the rotation at `now`. Starting it gives the page its full time. Nothing
    /// changes when it is so already, or when the carousel wasn't made with
    /// [`Carousel::rotating`].
    pub fn set_playing(&mut self, playing: bool, now: f64) {
        if self.playing() == playing {
            return;
        }
        if let Some(rotation) = &mut self.rotation {
            if playing {
                rotation.give(rotation.interval.as_secs_f64(), now);
            } else {
                rotation.timer = Timer::Stopped;
            }
        }
    }

    /// Holds the page for `reason` from `now` until [`Carousel::resume`] clears it. The page
    /// keeps the time it has left.
    pub fn pause(&mut self, reason: Pause, now: f64) {
        if let Some(rotation) = &mut self.rotation {
            rotation.hold(rotation.pauses | reason.bit(), now);
        }
    }

    /// Clears `reason`. The page's time runs on from `now` once no reason holds it.
    pub fn resume(&mut self, reason: Pause, now: f64) {
        if let Some(rotation) = &mut self.rotation {
            rotation.hold(rotation.pauses & !reason.bit(), now);
        }
    }

    /// When the host must call [`Carousel::tick`]. `None` while the carousel doesn't turn by
    /// itself or something pauses it.
    pub fn next_wake(&self) -> Option<f64> {
        match self.rotation.as_ref()?.timer {
            Timer::Running { due } => Some(due),
            Timer::Stopped | Timer::Held { .. } => None,
        }
    }

    /// Turns to the next page if the page's time is up at `now`, and from the last page to the
    /// first. One call turns at most one page, however late it comes, and the new page gets its
    /// full time from `now`. `None` when it isn't time yet, and when there is no other page.
    pub fn tick<C: Collection<Key = K> + ?Sized>(
        &mut self,
        slides: &C,
        now: f64,
    ) -> Option<Moved<K>> {
        if self.next_wake()? > now {
            return None;
        }
        self.restart(now);
        let next = (self.page(slides)? + 1) % self.page_count(slides);
        self.go(slides, next, Reason::Rotation, now)
    }

    /// Goes to `page`, for `reason`, at `now` seconds on the renderer's clock. `None` when the
    /// carousel is on that page already or there is no such page.
    ///
    /// In a rotating carousel the new page gets its full time. For a user's reason, which is any
    /// but [`Reason::App`] and [`Reason::Rotation`], the rotation stops, also when the carousel
    /// is on that page already.
    pub fn go<C: Collection<Key = K> + ?Sized>(
        &mut self,
        slides: &C,
        page: usize,
        reason: Reason,
        now: f64,
    ) -> Option<Moved<K>> {
        if page >= self.page_count(slides) {
            return None;
        }
        if reason.by_user() {
            self.set_playing(false, now);
        }
        if self.page(slides) == Some(page) {
            return None;
        }
        self.restart(now);
        let first = Cursor::from_trusted_index(slides, page * self.per_page.get());
        let scroll_to = Some(first.key().clone());
        self.place.heading = Some(first);
        Some(Moved {
            page,
            scroll_to,
            reason,
        })
    }

    /// The user scrolls the slides themselves at `now`, with a finger or a wheel. If they were
    /// gliding to a page, they no longer are: the carousel is back on the page they last rested
    /// on, until [`Carousel::rested`] says otherwise. `None` when that changes nothing.
    ///
    /// A rotating carousel gives the page its full time again, and stops if the page changed.
    pub fn grabbed<C: Collection<Key = K> + ?Sized>(
        &mut self,
        slides: &C,
        now: f64,
    ) -> Option<Moved<K>> {
        self.restart(now);
        let before = self.page(slides);
        self.place.heading = None;
        self.scrolled_from(slides, before, now)
    }

    fn restart(&mut self, now: f64) {
        if let Some(rotation) = &mut self.rotation {
            rotation.restart(now);
        }
    }

    /// The renderer says the slides came to rest at `slide` at `now`. `None` when the carousel
    /// was on that page already, as after a glide [`Carousel::go`] asked for, or when no row
    /// holds `slide`. A rotating carousel stops when the page changed.
    pub fn rested<C: Collection<Key = K> + ?Sized>(
        &mut self,
        slides: &C,
        slide: &K,
        now: f64,
    ) -> Option<Moved<K>> {
        let at = slides.index_of(slide)?;
        let before = self.page(slides);
        self.place = Place {
            rested: Some(Cursor::from_trusted_index(slides, at)),
            heading: None,
        };
        self.scrolled_from(slides, before, now)
    }

    fn scrolled_from<C: Collection<Key = K> + ?Sized>(
        &mut self,
        slides: &C,
        before: Option<usize>,
        now: f64,
    ) -> Option<Moved<K>> {
        let page = self.page(slides).filter(|&page| before != Some(page))?;
        self.set_playing(false, now);
        Some(Moved {
            page,
            scroll_to: None,
            reason: Reason::Scroll,
        })
    }
}
