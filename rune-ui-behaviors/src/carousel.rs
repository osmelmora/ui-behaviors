use std::borrow::Cow;
use std::cell::Cell;
use std::fmt::{Debug, Display};
use std::hash::Hash;
use std::rc::Rc;

use rune::{
    BoolHandler, Cx, El, IntersectionEntry, IntersectionSpec, KeyEvent, LiveRegion, PointerButton,
    PointerEvent, ScrollSnapAlign, ScrollSnapStop, ScrollSnapType, ScrollSpec, Transition, Tx,
    WheelEvent, col, el, row, text,
};
use ui_behaviors::carousel::{Moved, Pause, Reason};
use ui_behaviors::{
    Carousel as Model, Collection, KeyName, LayoutDirection, Mods, Orientation, Step,
};

use crate::calendar::StepButtonView;
use crate::keys::{self, Keys, rune_dir};
use crate::lens::Lens;

/// The share of the viewport's own area that must show for the rotation to go on.
const HALF: f32 = 0.5;

/// A carousel's state for the app to store: the [`ui_behaviors::Carousel`], and what is on its
/// way between it and Rune's scroll. Change the page through [`Carousel::go`], which also
/// scrolls, so the model is read-only from here.
#[derive(Clone, Debug)]
pub struct CarouselState<K> {
    model: Model<K>,
    /// Where Rune said the slides rest, until the next [`messenger`] tells the model.
    rested: Option<K>,
    /// The next [`messenger`] scrolls the slides to the page.
    glide: bool,
    /// The page's time is up, and the next [`messenger`] turns it.
    due: bool,
    /// How many messengers the view built.
    messages: u64,
    /// Whether it plays is settled: the app said so, or the slides have shown before. Until then
    /// a user who asked for less motion keeps it stopped.
    settled: bool,
}

impl<K> CarouselState<K> {
    /// Wraps `model`. The slides open on its page: call [`ui_behaviors::Carousel::go`] on it
    /// first to open on another than the first. A model made with
    /// [`ui_behaviors::Carousel::rotating`] makes the carousel turn by itself.
    pub fn new(model: Model<K>) -> Self {
        CarouselState {
            model,
            rested: None,
            glide: false,
            due: false,
            messages: 0,
            settled: false,
        }
    }

    /// The model, read-only. Change the page with [`Carousel::go`], and start or stop the
    /// rotation with [`Carousel::set_playing`].
    pub fn model(&self) -> &Model<K> {
        &self.model
    }
}

/// The words a carousel reads, each from the app's root state `S`, so a locale can live there.
/// Pages and slides count from 0. The defaults are English.
pub struct CarouselWords<S> {
    /// What the whole is, which a reader says in place of its role: "carousel".
    pub carousel: fn(&S) -> String,
    /// What each slide is, which a reader says in place of its role: "slide".
    pub slide: fn(&S) -> String,
    /// A slide's name, from its [`Collection::label`], its index and the count of slides: "Lake,
    /// 2 of 5", or "2 of 5" with an empty label.
    pub slide_name: fn(&S, &str, usize, usize) -> String,
    /// The Previous button's name: "Previous page".
    pub previous: fn(&S) -> String,
    /// The Next button's name: "Next page".
    pub next: fn(&S) -> String,
    /// The name of the list of indicators: "Choose a page".
    pub indicators: fn(&S) -> String,
    /// The name of one page's indicator: "Page 2".
    pub indicator: fn(&S, usize) -> String,
    /// What is said when the page changes, from the page and the count of pages: "Page 2 of 5".
    pub moved: fn(&S, usize, usize) -> String,
}

impl<S> Clone for CarouselWords<S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S> Copy for CarouselWords<S> {}

impl<S> Default for CarouselWords<S> {
    fn default() -> Self {
        CarouselWords {
            carousel: |_| "carousel".to_owned(),
            slide: |_| "slide".to_owned(),
            slide_name: |_, label, index, count| match label {
                "" => format!("{} of {count}", index + 1),
                label => format!("{label}, {} of {count}", index + 1),
            },
            previous: |_| "Previous page".to_owned(),
            next: |_| "Next page".to_owned(),
            indicators: |_| "Choose a page".to_owned(),
            indicator: |_, page| format!("Page {}", page + 1),
            moved: |_, page, count| format!("Page {} of {count}", page + 1),
        }
    }
}

/// The names of the button that stops and starts a carousel's rotation, each from the app's root
/// state `S`. They say what a press does. The defaults are English.
pub struct RotationWords<S> {
    /// While the carousel turns by itself: "Stop slide rotation".
    pub stop: fn(&S) -> String,
    /// While it doesn't: "Start slide rotation".
    pub start: fn(&S) -> String,
}

impl<S> Clone for RotationWords<S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S> Copy for RotationWords<S> {}

impl<S> Default for RotationWords<S> {
    fn default() -> Self {
        RotationWords {
            stop: |_| "Stop slide rotation".to_owned(),
            start: |_| "Start slide rotation".to_owned(),
        }
    }
}

/// Where a page rests in the viewport, along the carousel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SlideAlign {
    /// Against the viewport's start edge.
    #[default]
    Start,
    /// In the middle, so a slide narrower than the viewport shows a part of each neighbor.
    Center,
    /// Against the viewport's end edge.
    End,
}

/// One slide, for the kit's renderer. The kit returns the slide's box and content; the adapter
/// adds key, role, name, focus and snapping.
#[non_exhaustive]
pub struct SlideView<'a, K> {
    /// The slide's place, from 0.
    pub index: usize,
    /// The slide's key.
    pub key: &'a K,
    /// Its label in the app's rows.
    pub label: Cow<'a, str>,
    /// It is on the page the carousel is on. Any other slide is inert and no reader finds it,
    /// though a part of it may show beside the page.
    pub shown: bool,
}

/// One page's indicator, for the kit's renderer. The kit returns its look; the adapter adds
/// key, role, name, selected state, focus and the press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct IndicatorView {
    /// The page it goes to, from 0.
    pub page: usize,
    /// The carousel is on that page.
    pub selected: bool,
}

/// The button that stops and starts the rotation, for the kit's renderer. The kit returns its
/// look; the adapter adds key, role, name, focus and the press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PlayButtonView {
    /// The carousel turns by itself, so a press stops it.
    pub playing: bool,
}

/// A carousel's parts, each already wired, for the app to lay out inside [`Carousel::root`].
/// Leave out the ones it doesn't draw. Don't re-key any.
#[non_exhaustive]
pub struct CarouselParts {
    /// The scrolled slides. Size it by chaining on it, `viewport.h(240.0)`, and give it no
    /// padding and no gap: a space between slides belongs inside each slide's own box.
    pub viewport: El,
    /// The button that goes back a page.
    pub previous: El,
    /// The button that goes on a page.
    pub next: El,
    /// A `tablist` with one `tab` per page, in a row, or in a column in a vertical carousel.
    pub indicators: El,
    /// The button that stops and starts the rotation. `None` when the model doesn't turn by
    /// itself. Draw it first, before the slides and the other buttons, so that Tab and a reader
    /// meet it before what it stops.
    pub play: Option<El>,
}

type SlideRender<S, K> = Rc<dyn for<'a> Fn(&S, &SlideView<'a, K>) -> El>;
type ButtonRender<S> = Rc<dyn Fn(&S, &StepButtonView) -> El>;
type IndicatorRender<S> = Rc<dyn Fn(&S, &IndicatorView) -> El>;
type PlayRender<S> = Rc<dyn Fn(&S, &PlayButtonView) -> El>;
type OnPage<S, K> = Rc<dyn Fn(&mut S, &Moved<K>, &mut Tx)>;

/// Slides shown a page at a time, over the rows `C` in the app's root state `S`, its state a
/// [`CarouselState`] the app stores. A cheap descriptor: build it where needed, in `view` and in
/// a handler that goes to a page.
///
/// The user turns the pages by a swipe, a trackpad or a wheel along the carousel, by Previous and
/// Next, by the indicators, or by the keys. Rune scrolls, snaps and flings the slides, and each
/// swipe turns one page at most. The whole is a `region` described as "carousel", and each slide
/// a `group` described as "slide". Slides outside the page are inert and hidden from assistive
/// technology, so Tab and a reader meet only the page shown. A page change is said politely, but
/// for one by an indicator, whose own name says it.
///
/// **Rotation.** Over a model made with [`ui_behaviors::Carousel::rotating`] the carousel turns by
/// itself, from the last page to the first. The app calls [`Carousel::poll`] from its own `poll`,
/// and nothing turns without it. The app also draws [`CarouselParts::play`], the button that
/// stops and starts it. A page keeps the time it has left while the mouse is over the root, the
/// window is hidden, or less than half of the viewport's own area is on screen. So a viewport that
/// never shows half of itself never turns, such as one more than twice as tall as the window. The
/// rotation stops until the button or [`Carousel::set_playing`] starts it again when:
///
/// - the user turns the page, or presses Next, a key or an indicator that has nowhere to go
/// - keyboard focus comes into the root
/// - any focus comes into the slides, such as a press in a text field there
/// - the window opens the carousel for a user who asked the system for less motion, unless the
///   app called [`Carousel::set_playing`] before
///
/// A page it turns to by itself is not announced, and [`Carousel::on_page`] hears it with
/// [`Reason::Rotation`]. Taking the carousel out of the view holds it, and putting it back gives
/// the page its full time.
///
/// With the system's keyboard navigation off, as on a Mac by default, Tab skips the button as it
/// skips Previous and Next. Keyboard focus in the slides and the mouse over the root still stop or
/// hold the rotation, and a reader still finds the button.
///
/// To change the interval of a carousel on screen, call `rotating` on the model it has:
/// `CarouselState::new(state.model().clone().rotating(interval))` keeps its pauses and whether it
/// plays. A model made anew waits until the viewport comes on screen again, so one that already
/// shows stays still.
///
/// **Width.** The app sizes each slide to its share of the viewport along the carousel:
/// `.w_frac(1.0)` for one slide to a page, `.w_frac(1.0 / 3.0)` for three, and `h_frac` in a
/// vertical carousel. Slides of other sizes can leave two pages resting at one offset, so a
/// press on Next seems to do nothing.
///
/// **Changing the slides.** The app may add, remove and sort them at any time. With several to a
/// page, sorting can leave the current slide in the middle of a page: Rune then rests on the page
/// nearest to where the slides were, and the carousel follows. An app that removes the slide focus
/// is in moves focus itself.
///
/// **Keys.** Without modifiers, the arrows along the carousel, Home and End turn the page from
/// anywhere inside the root, Left and Right swapped right to left. In a vertical carousel so do
/// Page Up and Page Down. They are the carousel's even where they turn nothing. A control in a
/// slide that takes a key, such as a text field its arrows, keeps it. Focus in a slide that leaves
/// goes to the first slide of the new page, with the ring if it had one. The indicators are one
/// Tab stop, and there the arrows of both axes turn the page and focus follows. A press on an
/// indicator focuses it too. With [`Edge::Wrap`] Next, the arrows and the indicators go on from
/// the last page to the first, back through the slides between them: there is no endless loop.
///
/// [`Edge::Wrap`]: ui_behaviors::Edge::Wrap
///
/// **Handlers it takes.** An app or a kit that sets one of these on the element replaces the
/// adapter's, or is replaced by it:
///
/// - The root: key, role, role description, label and direction. Its key handler is chained
///   after one the body has (`chain_on_key`). With rotation so are its hover and focus-within
///   handlers.
/// - The viewport: key, scroll, snap type, direction, `on_scroll_snap`, `on_mount`, `on_wheel`,
///   which lets every wheel through, and `on_any_press`. With rotation also `on_intersection` and
///   `on_focus_within_change`.
/// - A slide: key, role, role description, label, focus, Tab index, snap align and snap stop,
///   and outside the page inert and hidden.
/// - A button: key, role, label, focus and `on_press`. Previous and Next also `aria_disabled` and
///   `aria_disabled_pressable`, with which Rune still offers assistive technology a press that
///   turns no page and stops the rotation. An indicator also its selected state, its place in the
///   set, the slide it controls and `on_key`.
///
/// Where this differs from vercel, beyond the model's differences ([`ui_behaviors::carousel`]):
///
/// - The keys turn the page from anywhere in the root. vercel takes them in the viewport only,
///   and leaves Page Up and Page Down to the browser.
/// - The viewport is no Tab stop, as vercel's is when nothing inside takes focus. The buttons
///   and the indicators are. An app that draws neither makes the viewport one:
///   `parts.viewport.focusable(true)`.
/// - The indicators wrap when the carousel does. vercel's always do.
/// - The indicator of the page shown names the page's first slide as the one it controls. The
///   others name none, as Rune names no element a reader can't find. vercel's name every slide of
///   their page.
/// - A page change is announced in words the app can set. vercel makes the slides a polite live
///   region, so a reader reads the new slide's content.
/// - With several slides to a page, a page rests against the viewport's start whatever
///   [`Carousel::align`] says. vercel aligns the page as a group.
/// - A press on a slide that shows beside the page does nothing. vercel goes to its page.
/// - A finger or a wheel that takes hold of the slides while they glide puts the carousel back on
///   the page they last rested on, until they rest. Rune tells a finger's press and not its pan,
///   so a tap does it too.
/// - Rune cuts a glide over more than two pages to its last two.
/// - Focus that a pointer brings into the slides stops the rotation too. In vercel only keyboard
///   focus does, so a page can turn away under someone who types in it.
/// - The rotation waits while less than half of the viewport's area shows. vercel's waits only
///   when nothing of the root does.
/// - A finger on the slides gives the page its full time from the press, so the page turns under
///   one held for longer than that. vercel's holds the page until the finger lifts.
/// - A change of layout that leaves the slides on another page counts as a scroll, and stops the
///   rotation. vercel moves the slides back to the page.
/// - [`Carousel::go`] is announced also while the carousel turns by itself. vercel's live region
///   is off then.
pub struct Carousel<S, C: Collection + ?Sized> {
    wiring: Wiring<S, C>,
    slide: SlideRender<S, C::Key>,
    button: Option<ButtonRender<S>>,
    indicator: IndicatorRender<S>,
    play: Option<PlayRender<S>>,
    rotation_words: RotationWords<S>,
}

struct Wiring<S, C: Collection + ?Sized> {
    keys: Keys,
    lens: Lens<S, C, CarouselState<C::Key>>,
    words: CarouselWords<S>,
    orientation: Orientation,
    align: SlideAlign,
    change: Option<OnPage<S, C::Key>>,
}

impl<S, C: Collection + ?Sized> Clone for Wiring<S, C> {
    fn clone(&self) -> Self {
        Wiring {
            keys: self.keys,
            lens: self.lens,
            words: self.words,
            orientation: self.orientation,
            align: self.align,
            change: self.change.clone(),
        }
    }
}

impl<S: 'static, C> Carousel<S, C>
where
    C: Collection + ?Sized + 'static,
    C::Key: Display + 'static,
{
    /// `scope` keys the root and prefixes its parts' keys: `scope/viewport`, `scope/previous`,
    /// `scope/next`, `scope/play`, `scope/indicators`, `scope/page/0` and on for the indicators,
    /// and `scope/slide/` with its key for a slide. Unique in the window.
    pub fn new(scope: &'static str, lens: Lens<S, C, CarouselState<C::Key>>) -> Self {
        Carousel {
            wiring: Wiring {
                keys: Keys::new(scope),
                lens,
                words: CarouselWords::default(),
                orientation: Orientation::default(),
                align: SlideAlign::default(),
                change: None,
            },
            slide: Rc::new(|_, slide| el().w_full().child(text(slide.label.to_string()))),
            button: None,
            indicator: Rc::new(|_, indicator| text((indicator.page + 1).to_string())),
            play: None,
            rotation_words: RotationWords::default(),
        }
    }

    /// The kit's box and content for one slide, its share of the viewport wide. Default: the
    /// label as text, as wide as the viewport.
    pub fn slide(mut self, render: impl Fn(&S, &SlideView<'_, C::Key>) -> El + 'static) -> Self {
        self.slide = Rc::new(render);
        self
    }

    /// The kit's visuals for Previous and Next. Default: an arrow as text.
    pub fn button(mut self, render: impl Fn(&S, &StepButtonView) -> El + 'static) -> Self {
        self.button = Some(Rc::new(render));
        self
    }

    /// The kit's visuals for one page's indicator. Default: the page's number as text.
    pub fn indicator(mut self, render: impl Fn(&S, &IndicatorView) -> El + 'static) -> Self {
        self.indicator = Rc::new(render);
        self
    }

    /// The kit's visuals for the button that stops and starts the rotation. Default: its name as
    /// text.
    pub fn play_button(mut self, render: impl Fn(&S, &PlayButtonView) -> El + 'static) -> Self {
        self.play = Some(Rc::new(render));
        self
    }

    /// The axis the slides run along. Default: [`Orientation::Horizontal`].
    pub fn orientation(mut self, orientation: Orientation) -> Self {
        self.wiring.orientation = orientation;
        self
    }

    /// Where a page of one slide rests in the viewport. A page of several rests at the start.
    /// Default: [`SlideAlign::Start`].
    pub fn align(mut self, align: SlideAlign) -> Self {
        self.wiring.align = align;
        self
    }

    /// The carousel's words. Default: [`CarouselWords::default`], in English.
    pub fn words(mut self, words: CarouselWords<S>) -> Self {
        self.wiring.words = words;
        self
    }

    /// The names of the button that stops and starts the rotation. Default:
    /// [`RotationWords::default`], in English.
    pub fn rotation_words(mut self, words: RotationWords<S>) -> Self {
        self.rotation_words = words;
        self
    }

    /// Called after the user changes the page or it turned by itself ([`Reason::Rotation`]), with
    /// the new page and why. Not called for [`Carousel::go`], so going to a page from the callback
    /// can't echo.
    pub fn on_page(mut self, f: impl Fn(&mut S, &Moved<C::Key>, &mut Tx) + 'static) -> Self {
        self.wiring.change = Some(Rc::new(f));
        self
    }

    /// The carousel's parts, for the app to lay out and wrap in [`Carousel::root`]. `dir` is the
    /// window's layout direction, [`Layer::direction`](crate::Layer::direction) where there is a
    /// layer. `cx` pins `S` to the view's root state, and says whether the user asked the system
    /// for less motion.
    pub fn view(&self, s: &S, cx: &Cx<S>, dir: LayoutDirection) -> CarouselParts {
        CarouselParts {
            viewport: self.viewport(s, cx.system_reduced_motion(), dir),
            previous: self.step_button(s, Step::Previous, dir),
            next: self.step_button(s, Step::Next, dir),
            indicators: self.indicators(s, dir),
            play: self.rotates(s).then(|| self.play_element(s)),
        }
    }

    fn rotates(&self, s: &S) -> bool {
        (self.wiring.lens.read)(s).1.model.interval().is_some()
    }

    /// The app's layout of the parts, `body`, as the region named `label`, such as "Photos".
    /// `dir` is the direction [`Carousel::view`] was given: the body is laid out in it and the
    /// arrows read by it.
    pub fn root(&self, s: &S, label: &str, dir: LayoutDirection, body: El) -> El {
        let wiring = self.wiring.clone();
        let root = body
            .key(self.wiring.keys.owner())
            .role("region")
            .role_description((self.wiring.words.carousel)(s))
            .label(label)
            .dir(rune_dir(dir))
            .chain_on_key(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| wiring.key(s, ev, dir, tx));
        if !self.rotates(s) {
            return root;
        }
        let (hovers, focuses) = (self.wiring.clone(), self.wiring.clone());
        root.chain_on_hover_change_handler(BoolHandler::new(
            move |s: &mut S, over: bool, tx: &mut Tx| hovers.hold(s, Pause::Hover, over, tx),
        ))
        .chain_on_focus_within_change(move |s: &mut S, within, tx: &mut Tx| {
            // A press on the play button focuses it without a ring, and must find it playing.
            if within && tx.focus_visible() {
                focuses.set_playing(s, false, tx);
            }
        })
    }

    /// The app goes to `page`, from 0: a thumbnail, a link, a restored session. Call it from a
    /// handler, which may have added the page's slides itself. The slides glide there, the page
    /// is announced, and focus in a slide that leaves goes to the new page. Returns whether the
    /// page changed: not when the carousel is on it already, or has no such page.
    pub fn go(&self, s: &mut S, page: usize, tx: &mut Tx) -> bool {
        self.wiring.go(s, page, Reason::App, tx)
    }

    /// The app starts or stops the rotation, as while a video in a slide plays. Starting it gives
    /// the page its full time. It also starts for a user who asked the system for less motion, so
    /// ask them first. Nothing happens when the model doesn't turn by itself.
    pub fn set_playing(&self, s: &mut S, playing: bool, tx: &mut Tx) {
        (self.wiring.lens.split)(s).1.settled = true;
        self.wiring.set_playing(s, playing, tx);
    }

    /// Call from the app's `poll` every frame when the model turns by itself. It holds the page
    /// while the window is hidden, and asks for a wake when the page's time is up. Then it returns
    /// `true`, and the app's `poll` must return that too: the page turns as the view draws the
    /// carousel again. A carousel the view leaves out stays as it is.
    pub fn poll(&self, s: &mut S, now: f64, tx: &mut Tx) -> bool {
        let hidden = !tx.window_visible();
        let state = (self.wiring.lens.split)(s).1;
        hold(&mut state.model, Pause::Hidden, hidden, now);
        let Some(due) = state.model.next_wake() else {
            return false;
        };
        if due > now {
            tx.wake_at(due);
            return false;
        }
        let asks = !std::mem::replace(&mut state.due, true);
        state.messages += u64::from(asks);
        asks
    }

    fn viewport(&self, s: &S, less_motion: bool, dir: LayoutDirection) -> El {
        let (slides, state) = (self.wiring.lens.read)(s);
        let viewport = match self.wiring.orientation {
            Orientation::Horizontal => row()
                .scroll_x()
                .scroll_snap_type(ScrollSnapType::x_mandatory()),
            Orientation::Vertical => col()
                .scroll(ScrollSpec::default())
                .scroll_snap_type(ScrollSnapType::y_mandatory()),
        };
        let shown = state.model.shown(slides);
        let wiring = &self.wiring;
        let (opens, rests, wheels, presses) = (
            wiring.clone(),
            wiring.clone(),
            wiring.clone(),
            wiring.clone(),
        );
        let viewport = viewport
            .key(wiring.viewport_key())
            .dir(rune_dir(dir))
            .children((0..slides.len()).map(|i| self.slide_element(s, i, shown.contains(&i))))
            .child(messenger(wiring.clone(), state.messages, dir))
            .on_mount(move |s: &mut S, tx: &mut Tx| {
                opens.opened(s, less_motion, tx);
                opens.scroll(s, dir, Motion::Instant, tx);
            })
            .on_scroll_snap(move |s: &mut S, slide: Option<&str>| rests.rests_on(s, slide))
            .on_wheel(move |s: &mut S, ev: WheelEvent, tx: &mut Tx| {
                let changed = wheels.turned_by(&ev) && wheels.grabbed(s, tx);
                // Lets the wheel through either way. Declining it would draw nothing new.
                if changed {
                    tx.release_wheel_owner();
                }
                changed
            })
            .on_any_press(
                move |s: &mut S, _: PointerButton, p: PointerEvent, tx: &mut Tx| {
                    let inside = (0.0..=p.w).contains(&p.x) && (0.0..=p.h).contains(&p.y);
                    if !(p.touch() && inside && presses.grabbed(s, tx)) {
                        tx.live_only();
                    }
                },
            );
        if !self.rotates(s) {
            return viewport;
        }
        let (shows, focuses) = (wiring.clone(), wiring.clone());
        viewport
            .on_intersection(
                IntersectionSpec::new().threshold(HALF),
                move |s: &mut S, seen: IntersectionEntry, tx: &mut Tx| {
                    shows.hold(s, Pause::Offscreen, seen.intersection_ratio < HALF, tx);
                },
            )
            .on_focus_within_change(move |s: &mut S, within, tx: &mut Tx| {
                if within {
                    focuses.set_playing(s, false, tx);
                }
            })
    }

    /// One slide: the kit's look, and what makes it a slide. Only the first slide of a page
    /// snaps, so Rune's every report names a page. A slide takes focus from the adapter alone,
    /// when the one focus was in has left.
    fn slide_element(&self, s: &S, index: usize, shown: bool) -> El {
        let (slides, state) = (self.wiring.lens.read)(s);
        let words = &self.wiring.words;
        let key = slides.key(index);
        let view = SlideView {
            index,
            key: &key,
            label: slides.label(index),
            shown,
        };
        let name = (words.slide_name)(s, &view.label, index, slides.len());
        let mut slide = (self.slide)(s, &view)
            .key(self.wiring.slide_key(&key))
            .role("group")
            .role_description((words.slide)(s))
            .label(name)
            .focusable(true)
            .tab_index(-1)
            .keyboard_focus_only();
        if !shown {
            slide = slide.inert().a11y_hidden();
        }
        let per_page = state.model.per_page().get();
        if !index.is_multiple_of(per_page) {
            return slide.scroll_snap_align(ScrollSnapAlign::None);
        }
        let align = match self.wiring.page_align(per_page) {
            SlideAlign::Start => ScrollSnapAlign::Start,
            SlideAlign::Center => ScrollSnapAlign::Center,
            SlideAlign::End => ScrollSnapAlign::End,
        };
        slide
            .scroll_snap_align(align)
            .scroll_snap_stop(ScrollSnapStop::Always)
    }

    /// Previous or Next. A disabled one still takes focus, and its press turns no page but stops
    /// the rotation, as any turn by the user does. Rune offers assistive technology that press too.
    fn step_button(&self, s: &S, step: Step, dir: LayoutDirection) -> El {
        let (slides, state) = (self.wiring.lens.read)(s);
        let words = &self.wiring.words;
        let forward = step == Step::Next;
        let (part, name, reason) = match forward {
            true => ("next", words.next, Reason::Next),
            false => ("previous", words.previous, Reason::Previous),
        };
        let view = StepButtonView {
            forward,
            disabled: state.model.step_target(slides, step).is_none(),
            dir,
        };
        let look = match &self.button {
            Some(render) => render(s, &view),
            None => text(arrow(self.wiring.orientation, &view)),
        };
        let wiring = self.wiring.clone();
        look.key(self.wiring.keys.part(part))
            .role("button")
            .label(name(s))
            .focusable(true)
            .aria_disabled(view.disabled)
            .aria_disabled_pressable(true)
            .press_on_return()
            .on_press(move |s: &mut S, tx: &mut Tx| {
                wiring.step(s, step, reason, tx);
            })
    }

    /// The button that stops and starts the rotation. A press does what its name said when it was
    /// drawn, whatever stopped the rotation since.
    fn play_element(&self, s: &S) -> El {
        let playing = (self.wiring.lens.read)(s).1.model.playing();
        let name = match playing {
            true => (self.rotation_words.stop)(s),
            false => (self.rotation_words.start)(s),
        };
        let look = match &self.play {
            Some(render) => render(s, &PlayButtonView { playing }),
            None => text(name.clone()),
        };
        let wiring = self.wiring.clone();
        look.key(self.wiring.keys.part("play"))
            .role("button")
            .label(name)
            .focusable(true)
            .press_on_return()
            .on_press(move |s: &mut S, tx: &mut Tx| wiring.set_playing(s, !playing, tx))
    }

    fn indicators(&self, s: &S, dir: LayoutDirection) -> El {
        let (slides, state) = (self.wiring.lens.read)(s);
        let words = &self.wiring.words;
        let on = state.model.page(slides);
        let count = state.model.page_count(slides);
        let per_page = state.model.per_page().get();
        let tabs = (0..count).map(|page| {
            let view = IndicatorView {
                page,
                selected: on == Some(page),
            };
            let (key, press) = (self.wiring.clone(), self.wiring.clone());
            (self.indicator)(s, &view)
                .key(self.wiring.indicator_key(page))
                .role("tab")
                .label((words.indicator)(s, page))
                .focusable(true)
                .focus_selected(view.selected)
                .position_in_set(page + 1, count)
                .controls(self.wiring.slide_key(&slides.key(page * per_page)))
                .on_key(keys::shows_ring(
                    move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                        key.indicator_key_down(s, ev, dir, tx)
                    },
                ))
                .press_on_return()
                .on_press(move |s: &mut S, tx: &mut Tx| {
                    press.go(s, page, Reason::Indicator, tx);
                    // Its name says the page, and a reader's press leaves focus where it was.
                    let ring = tx.focus_visible();
                    tx.focus(press.indicator_key(page), ring);
                })
        });
        let (list, along) = match self.wiring.orientation {
            Orientation::Horizontal => (row(), rune::Orientation::Horizontal),
            Orientation::Vertical => (col(), rune::Orientation::Vertical),
        };
        list.key(self.wiring.keys.part("indicators"))
            .role("tablist")
            .label((words.indicators)(s))
            .orientation(along)
            .focus_group()
            .children(tabs)
    }
}

fn arrow(orientation: Orientation, button: &StepButtonView) -> &'static str {
    let rtl = button.dir == LayoutDirection::RightToLeft;
    match orientation {
        Orientation::Horizontal if button.forward != rtl => "›",
        Orientation::Horizontal => "‹",
        Orientation::Vertical if button.forward => "↓",
        Orientation::Vertical => "↑",
    }
}

fn hold<K: Clone + Eq + Hash + Debug>(model: &mut Model<K>, why: Pause, on: bool, now: f64) {
    match on {
        true => model.pause(why, now),
        false => model.resume(why, now),
    }
}

/// An empty element that runs [`Wiring::deliver`] as it mounts, once per `number`.
///
/// Rune tells where the slides rest to a handler with no `Tx`, which can neither read focus nor
/// call the app. A press has one, but the slides it goes to may not be laid out yet, when the app
/// added them in the same handler. A messenger mounts after the commit that follows, so it has
/// both. A page whose time is up turns here for a third reason: only a carousel the view has
/// mounts one. It has no transition: one still leaving would be taken for the next.
fn messenger<S: 'static, C>(wiring: Wiring<S, C>, number: u64, dir: LayoutDirection) -> El
where
    C: Collection + ?Sized + 'static,
    C::Key: Display + 'static,
{
    el().key(wiring.keys.tick(number))
        .size(0.0, 0.0)
        .absolute(0.0, 0.0)
        .a11y_hidden()
        .transition(Transition::none())
        .on_mount(move |s: &mut S, tx: &mut Tx| wiring.deliver(s, dir, tx))
}

#[derive(Clone, Copy)]
enum Motion {
    Glide,
    Instant,
}

impl<S: 'static, C> Wiring<S, C>
where
    C: Collection + ?Sized + 'static,
    C::Key: Display + 'static,
{
    fn viewport_key(&self) -> String {
        self.keys.part("viewport")
    }

    fn slide_key(&self, slide: &C::Key) -> String {
        self.keys.part(&format!("slide/{slide}"))
    }

    fn indicator_key(&self, page: usize) -> String {
        self.keys.part(&format!("page/{page}"))
    }

    /// Where a page rests: [`Carousel::align`] is for a page of one slide.
    fn page_align(&self, per_page: usize) -> SlideAlign {
        match per_page {
            1 => self.align,
            _ => SlideAlign::Start,
        }
    }

    fn key(&self, s: &mut S, ev: &KeyEvent, dir: LayoutDirection, tx: &mut Tx) -> bool {
        let Some(press) = keys::press(ev, tx).filter(|press| press.mods == Mods::NONE) else {
            return false;
        };
        let step = match (press.key, self.orientation) {
            (KeyName::PageUp, Orientation::Vertical) => Some(Step::Previous),
            (KeyName::PageDown, Orientation::Vertical) => Some(Step::Next),
            (key, orientation) => Step::from_key(key, orientation, dir),
        };
        let Some(step) = step else {
            return false;
        };
        self.step(s, step, Reason::Keys, tx);
        if let Some(focused) = keys::lacks_ring(ev, tx) {
            self.show_ring(s, focused, tx);
        }
        true
    }

    /// An app's own element in a slide may share its key with one in another, so the slide that
    /// holds it says which.
    fn show_ring(&self, s: &S, focused: String, tx: &mut Tx) {
        let (slides, _) = (self.lens.read)(s);
        let slide = (0..slides.len())
            .map(|i| self.slide_key(&slides.key(i)))
            .find(|slide| tx.focus_within(slide));
        match slide {
            Some(slide) if slide != focused => tx.focus_in(slide, focused, true),
            Some(_) => tx.return_focus(focused, true),
            None => {}
        }
    }

    fn indicator_key_down(
        &self,
        s: &mut S,
        ev: &KeyEvent,
        dir: LayoutDirection,
        tx: &mut Tx,
    ) -> bool {
        let Some(press) = keys::press(ev, tx).filter(|press| press.mods == Mods::NONE) else {
            return false;
        };
        let along = |orientation| Step::from_key(press.key, orientation, dir);
        let Some(step) = along(Orientation::Horizontal).or_else(|| along(Orientation::Vertical))
        else {
            return false;
        };
        if let Some(page) = self.step(s, step, Reason::Indicator, tx) {
            tx.focus(self.indicator_key(page), true);
        }
        true
    }

    /// Steps the page, and returns the one it went to. A step with nowhere to go still goes to the
    /// page shown, which stops the rotation.
    fn step(&self, s: &mut S, step: Step, reason: Reason, tx: &mut Tx) -> Option<usize> {
        self.catch_up(s, tx);
        let (slides, state) = (self.lens.read)(s);
        let target = state.model.step_target(slides, step);
        let page = target.or_else(|| state.model.page(slides))?;
        self.go(s, page, reason, tx).then_some(page)
    }

    fn set_playing(&self, s: &mut S, playing: bool, tx: &mut Tx) {
        let model = &mut (self.lens.split)(s).1.model;
        model.set_playing(playing, tx.clock());
        self.wake(s, tx);
    }

    fn hold(&self, s: &mut S, why: Pause, on: bool, tx: &mut Tx) {
        hold(&mut (self.lens.split)(s).1.model, why, on, tx.clock());
        self.wake(s, tx);
    }

    /// Asks for the frame the page's time is up on. No poll may come after this handler.
    fn wake(&self, s: &S, tx: &mut Tx) {
        if let Some(due) = (self.lens.read)(s).1.model.next_wake() {
            tx.wake_at(due);
        }
    }

    /// The viewport came into the view. Rune says later whether it is on screen, and says nothing
    /// when it isn't. The page gets its full time, as starting the rotation gives it.
    fn opened(&self, s: &mut S, less_motion: bool, tx: &mut Tx) {
        let state = (self.lens.split)(s).1;
        let plays = state.model.playing() && (state.settled || !less_motion);
        state.settled = true;
        state.due = false;
        self.hold(s, Pause::Offscreen, true, tx);
        self.set_playing(s, false, tx);
        self.set_playing(s, plays, tx);
    }

    fn go(&self, s: &mut S, page: usize, reason: Reason, tx: &mut Tx) -> bool {
        self.catch_up(s, tx);
        self.change(s, tx, |model, slides, now| {
            model.go(slides, page, reason, now)
        })
    }

    /// The user takes the slides over, so no glide of ours starts after this. Returns whether the
    /// page changed.
    fn grabbed(&self, s: &mut S, tx: &mut Tx) -> bool {
        let caught_up = self.catch_up(s, tx);
        (self.lens.split)(s).1.glide = false;
        self.change(s, tx, |model, slides, now| model.grabbed(slides, now)) || caught_up
    }

    /// Whether Rune scrolls the slides by this wheel, and not what is around them. A wheel that is
    /// mostly sideways goes to a horizontal viewport, and any other to a vertical one by its
    /// vertical part. Shift turns a mouse's wheel sideways, which macOS does itself, and leaves a
    /// trackpad there alone.
    fn turned_by(&self, ev: &WheelEvent) -> bool {
        let turned = ev.mods.shift
            && !ev.mods.ctrl
            && ev.dx == 0.0
            && !(cfg!(target_os = "macos") && ev.precise);
        let (dx, dy) = match turned {
            true => (ev.dy, 0.0),
            false => (ev.dx, ev.dy),
        };
        match self.orientation {
            Orientation::Horizontal => dx.abs() > dy.abs(),
            Orientation::Vertical => dy != 0.0,
        }
    }

    /// Rune's report, for the next messenger. It names the slide by its element's key.
    fn rests_on(&self, s: &mut S, element: Option<&str>) {
        let (slides, state) = (self.lens.split)(s);
        let mut firsts = (0..slides.len())
            .step_by(state.model.per_page().get())
            .map(|i| slides.key(i));
        if let Some(slide) = firsts.find(|slide| element == Some(&self.slide_key(slide))) {
            state.rested = Some(slide);
            state.messages += 1;
        }
    }

    fn deliver(&self, s: &mut S, dir: LayoutDirection, tx: &mut Tx) {
        let state = (self.lens.split)(s).1;
        let glide = std::mem::take(&mut state.glide);
        let due = std::mem::take(&mut state.due);
        self.catch_up(s, tx);
        if due {
            self.change(s, tx, |model, slides, now| model.tick(slides, now));
            self.wake(s, tx);
        }
        // A page it turned to, or the app went to as it heard of this one, is the next
        // messenger's: its slides may not be laid out yet.
        if glide && !(self.lens.read)(s).1.glide {
            self.scroll(s, dir, Motion::Glide, tx);
        }
    }

    /// Tells the model where the slides came to rest, if Rune said so since the last message.
    fn catch_up(&self, s: &mut S, tx: &mut Tx) -> bool {
        let Some(slide) = (self.lens.split)(s).1.rested.take() else {
            return false;
        };
        self.change(s, tx, |model, slides, now| {
            model.rested(slides, &slide, now)
        })
    }

    /// Runs `input` on the model, and carries out the page change it makes: focus, the scroll,
    /// what is said and the app's callback. Returns whether the page changed.
    fn change(
        &self,
        s: &mut S,
        tx: &mut Tx,
        input: impl FnOnce(&mut Model<C::Key>, &C, f64) -> Option<Moved<C::Key>>,
    ) -> bool {
        let (slides, state) = (self.lens.split)(s);
        let before = state.model.shown(slides);
        let Some(moved) = input(&mut state.model, slides, tx.clock()) else {
            return false;
        };
        if moved.scroll_to.is_some() {
            state.glide = true;
            state.messages += 1;
        }
        let after = state.model.shown(slides);
        let count = state.model.page_count(slides);
        let mut leaving = before.filter(|i| !after.contains(i));
        if leaving.any(|i| tx.focus_within(&self.slide_key(&slides.key(i)))) {
            let ring = tx.focus_visible();
            tx.focus(self.slide_key(&slides.key(after.start)), ring);
        }
        // An indicator's own name says it, and a page that turns by itself talks over no one.
        if !matches!(moved.reason, Reason::Indicator | Reason::Rotation) {
            let said = (self.words.moved)(s, moved.page, count);
            tx.announce(said, LiveRegion::Polite);
        }
        if let Some(change) = self.change.as_ref().filter(|_| moved.reason != Reason::App) {
            change(s, &moved, tx);
        }
        true
    }

    /// Scrolls the page the carousel is on to where it rests.
    ///
    /// The offset is how far the page's first slide lies from the first slide of all, less the
    /// part of the viewport the alignment leaves before it. Both slides scroll alike, so the
    /// distance is the same at any offset, and it counts from the right edge right to left, as
    /// Rune's offset does. Rune then rests on the slide that snaps nearest.
    fn scroll(&self, s: &mut S, dir: LayoutDirection, motion: Motion, tx: &mut Tx) {
        let (slides, state) = (self.lens.read)(s);
        let Some(page) = state.model.page(slides) else {
            return;
        };
        let per_page = state.model.per_page().get();
        let before = match self.page_align(per_page) {
            SlideAlign::Start => 0.0,
            SlideAlign::Center => 0.5,
            SlideAlign::End => 1.0,
        };
        let orientation = self.orientation;
        let to = self.slide_key(&slides.key(page * per_page));
        let viewport = self.viewport_key();
        let laid: Rc<Cell<[Option<[f32; 4]>; 2]>> = Rc::default();
        for (i, key) in [viewport.clone(), self.slide_key(&slides.key(0))]
            .into_iter()
            .enumerate()
        {
            let laid = Rc::clone(&laid);
            tx.read_layout(key, move |_: &mut S, rect, _: &mut Tx| {
                let mut rects = laid.get();
                rects[i] = rect;
                laid.set(rects);
            });
        }
        tx.read_layout(to, move |_: &mut S, rect, tx: &mut Tx| {
            let ([Some(view), Some(first)], Some(to)) = (laid.get(), rect) else {
                return;
            };
            let (x, y) = match (orientation, dir) {
                (Orientation::Vertical, _) => (0.0, to[1] - first[1] - before * (view[3] - to[3])),
                (_, LayoutDirection::LeftToRight) => {
                    (to[0] - first[0] - before * (view[2] - to[2]), 0.0)
                }
                (_, LayoutDirection::RightToLeft) => (
                    first[0] + first[2] - to[0] - to[2] - before * (view[2] - to[2]),
                    0.0,
                ),
            };
            match motion {
                Motion::Glide => tx.scroll_to(viewport, x, y),
                Motion::Instant => tx.scroll_to_instant(viewport, x, y),
            }
        });
    }
}
