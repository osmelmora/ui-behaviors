use std::rc::Rc;

use rune::{Current, Cx, El, Tx, el, row, text};
use ui_behaviors::pagination::{GapSide, PageItem, PageRange, PageStep, clamp_page};

use crate::keys::Keys;

/// One page of the list, for the kit's renderer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PageView {
    /// The page it leads to, from 1.
    pub page: usize,
    /// It is the page the app shows now. The adapter tells a screen reader so, and the kit draws
    /// it.
    pub current: bool,
    /// The whole pagination is disabled.
    pub disabled: bool,
}

/// First, Previous, Next or Last, for the kit's renderer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PageStepView {
    /// Which step it is.
    pub step: PageStep,
    /// The page it leads to: at the end it goes to, the page shown now.
    pub page: usize,
    /// It is at the end it goes to, or the whole pagination is disabled, so it does nothing.
    pub disabled: bool,
}

type Look<S, V> = Rc<dyn Fn(&S, &V) -> El>;
type PerPage<S> = Rc<dyn Fn(&S, usize) -> String>;
type OnChange<S> = Rc<dyn Fn(&mut S, usize, &mut Tx)>;

/// Moves through pages of results: a list of page numbers with a gap where pages are left out,
/// and First, Previous, Next and Last around it. A cheap descriptor over the app's own page
/// number in its root state `S`. Build it in `view`.
///
/// The whole is a `navigation` landmark with a name, holding a `list`. Each page and each step is
/// a button in a list item and a Tab stop. The page shown now reads as the current page. A gap is
/// drawn and never read, since the pages on each side of it say what is left out.
///
/// A press, Space, Enter or an assistive Click on a page or a step calls
/// [`Pagination::on_change`] with the page it leads to, and focus stays on it. On the current page
/// it does nothing. A step at the end it goes to reads as disabled and does nothing, and it keeps
/// its place in the Tab order and the focus it has, so Next pressed up to the last page doesn't
/// lose it. Focus on a page that leaves the list, as when the app has fewer pages after a press,
/// goes to the current page.
///
/// **Width.** The list holds as many entries on every page ([`PageRange::items`]). Draw the pages
/// and the gaps at one width, and nothing moves under the pointer while paging. A new page list
/// lands at once (`El::instant_changes`), as in a browser. A look that animates on its own calls
/// `El::animated_changes`.
///
/// **Glyphs.** A button reads its name alone, whatever it draws. Rune reads the words a link
/// draws when its name doesn't hold them, so with [`Pagination::href`] a step drawn as "›" in a
/// box reads "›" after its name. Call `El::a11y_hidden` on that text.
///
/// **Links.** With [`Pagination::href`], each page and step is a link instead, and Rune follows
/// it. A screen reader hears a link, without its URL.
///
/// Each control's key is `scope/page/` and its number, or `scope/first`, `scope/previous`,
/// `scope/next` and `scope/last`. The adapter sets a control's key, role, name, `focusable`,
/// `press_on_return`, `on_press`, `aria_disabled`, `current`, `focus_selected`, and with links
/// `href` and `tab_index`. It sets `focus_return` on each control's list item, and makes a gap
/// `inert`, so a control the gap's look draws takes no focus. The kit's renderers set none of
/// those. It sets no key handler, so Tab passes its buttons over while the user has Full Keyboard
/// Access off, as it does any other button.
///
/// Where this differs from vercel, beyond the model's differences ([`ui_behaviors::pagination`]):
///
/// - The page is the app's. [`Pagination::on_change`] gives no reason and can't be canceled: an
///   app that refuses the page leaves its own number as it was. To go to a page from elsewhere,
///   the app sets that number.
/// - With links the app hears nothing. vercel calls its `onPageChange` and then lets the browser
///   follow the link.
/// - vercel puts focus back when a framework draws the pressed control again. Here each control
///   is keyed by its page, so focus stays.
/// - A gap's list item is hidden with its ellipsis. vercel hides the ellipsis and leaves an empty
///   item to read.
/// - Return held down pages once, and a browser's button repeats.
///
/// A limitation: each view fixes where its controls lead, so two pointer presses on Next before
/// Rune draws the first one's page both go to that page. Two keys go two pages.
///
/// ```
/// use rune_ui_behaviors::Pagination;
/// use rune_ui_behaviors::rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, Tx, text};
/// use rune_ui_behaviors::ui_behaviors::pagination::PageStep;
///
/// struct App {
///     page: usize,
/// }
///
/// fn view(s: &App, cx: &mut Cx<App>) -> El {
///     Pagination::new("results")
///         .step(PageStep::Previous, "Previous page", |_, _| text("‹").w(32.0))
///         .step(PageStep::Next, "Next page", |_, _| text("›").w(32.0))
///         .page(|_, page| format!("Page {page}"), |_, view| text(view.page.to_string()).w(32.0))
///         .gap(|_, _| text("…").w(32.0))
///         .on_change(|s: &mut App, page, _: &mut Tx| s.page = page)
///         .view(s, cx, "Results pages", s.page, 10)
/// }
///
/// let mut rt = Runtime::new(App { page: 1 }, view, (640.0, 320.0), Env::default());
/// rt.frame(0.0);
/// // Past Previous and page 1, onto page 2.
/// for key in [Key::Tab, Key::Tab, Key::Tab, Key::Enter] {
///     rt.key(KeyEvent { key, mods: Mods::default() });
///     rt.frame(1.0 / 60.0);
/// }
/// assert_eq!(rt.state.page, 2);
/// ```
pub struct Pagination<S> {
    keys: Keys,
    range: PageRange,
    disabled: bool,
    list: Rc<dyn Fn(&S) -> El>,
    name: PerPage<S>,
    page: Look<S, PageView>,
    gap: Look<S, GapSide>,
    steps: Vec<Step<S>>,
    href: Option<PerPage<S>>,
    change: Option<OnChange<S>>,
}

struct Step<S> {
    step: PageStep,
    name: String,
    look: Look<S, PageStepView>,
}

impl<S: 'static> Pagination<S> {
    /// `scope` keys the landmark and prefixes its parts' keys; unique in the window.
    pub fn new(scope: &'static str) -> Self {
        Pagination {
            keys: Keys::new(scope),
            range: PageRange::default(),
            disabled: false,
            list: Rc::new(|_| row()),
            name: Rc::new(|_, page| page.to_string()),
            page: Rc::new(|_, view| text(view.page.to_string())),
            gap: Rc::new(|_, _| text("…")),
            steps: Vec::new(),
            href: None,
            change: None,
        }
    }

    /// How many pages show around the current one and at each end. Default: one and one.
    pub fn range(mut self, range: PageRange) -> Self {
        self.range = range;
        self
    }

    /// The kit's box around the steps and pages, such as `row().gap(4.0)`. Default: `row()`.
    pub fn list(mut self, render: impl Fn(&S) -> El + 'static) -> Self {
        self.list = Rc::new(render);
        self
    }

    /// What assistive technology reads for a page, given its number, and the kit's look of it.
    /// Default: the number for both.
    pub fn page(
        mut self,
        name: impl Fn(&S, usize) -> String + 'static,
        render: impl Fn(&S, &PageView) -> El + 'static,
    ) -> Self {
        self.name = Rc::new(name);
        self.page = Rc::new(render);
        self
    }

    /// The kit's look of a gap, which is never read. Default: "…".
    pub fn gap(mut self, render: impl Fn(&S, GapSide) -> El + 'static) -> Self {
        self.gap = Rc::new(move |s, side| render(s, *side));
        self
    }

    /// Adds a step that assistive technology reads as `name`, with the kit's look of it. First and
    /// Previous go before the pages, Next and Last after them, whatever order they are added in.
    /// A step that isn't added doesn't show, and one added again replaces the first.
    pub fn step(
        mut self,
        step: PageStep,
        name: impl Into<String>,
        render: impl Fn(&S, &PageStepView) -> El + 'static,
    ) -> Self {
        self.steps.retain(|added| added.step != step);
        self.steps.push(Step {
            step,
            name: name.into(),
            look: Rc::new(render),
        });
        self
    }

    /// Makes every page and step a link to the URL `href` gives for its page, the current page's
    /// included. Rune follows a press on it (`El::href`), [`Pagination::on_change`] isn't called,
    /// and the app reads the page from its route. A link at the end it goes to has no URL and
    /// leaves the Tab order, as in vercel's.
    ///
    /// On the web give a relative URL, such as `?page=4`, which the app's `App::same_tab_router`
    /// gets first. Rune opens an absolute one in a new tab. Outside the web Rune opens no
    /// relative URL, so there use [`Pagination::on_change`] alone.
    pub fn href(mut self, href: impl Fn(&S, usize) -> String + 'static) -> Self {
        self.href = Some(Rc::new(href));
        self
    }

    /// `true` makes every page and step read as disabled and do nothing, like a step at its end,
    /// such as while a page loads. Default: `false`.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Called with the page the user goes to, from 1, which the app stores. Not called for the
    /// page shown now.
    pub fn on_change(mut self, change: impl Fn(&mut S, usize, &mut Tx) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }

    /// The landmark named `name`, showing `page` out of `pages`, both from 1. A page outside the
    /// range shows as the nearest one, and no pages as one. [`page_count`] says how many pages a
    /// number of results fills. `cx` pins `S` to the view's root state.
    ///
    /// [`page_count`]: ui_behaviors::pagination::page_count
    pub fn view(&self, s: &S, _cx: &Cx<S>, name: &str, page: usize, pages: usize) -> El {
        let pages = pages.max(1);
        let page = clamp_page(page, pages);
        let steps = |sides: [PageStep; 2]| {
            let added = sides.map(|side| self.steps.iter().find(|step| step.step == side));
            let added = added.into_iter().flatten();
            added.map(|step| self.step_item(s, step, page, pages))
        };
        let items = self.range.items(page, pages).into_iter();
        let list = (self.list)(s)
            .key(self.keys.part("list"))
            .role("list")
            .instant_changes()
            .children(steps([PageStep::First, PageStep::Previous]))
            .children(items.map(|item| match item {
                PageItem::Page(to) => self.page_item(s, to, page),
                PageItem::Gap(side) => self.gap_item(s, side),
            }))
            .children(steps([PageStep::Next, PageStep::Last]));
        el().key(self.keys.owner())
            .role("navigation")
            .label(name)
            .child(list)
    }

    fn page_item(&self, s: &S, to: usize, page: usize) -> El {
        let view = PageView {
            page: to,
            current: to == page,
            disabled: self.disabled,
        };
        let control = self
            .control(s, (self.page)(s, &view), Some(to), page)
            .label((self.name)(s, to));
        // Focus on a page that goes away comes back to the current page (`item`).
        let control = match view.current {
            true => control.current(Current::Page).focus_selected(true),
            false => control,
        };
        self.item(&format!("page/{to}"), control)
    }

    fn step_item(&self, s: &S, step: &Step<S>, page: usize, pages: usize) -> El {
        let to = step.step.target(page, pages);
        let view = PageStepView {
            step: step.step,
            page: to.unwrap_or(page),
            disabled: self.disabled || to.is_none(),
        };
        let part = match step.step {
            PageStep::First => "first",
            PageStep::Previous => "previous",
            PageStep::Next => "next",
            PageStep::Last => "last",
        };
        let control = self
            .control(s, (step.look)(s, &view), to, page)
            .label(step.name.clone());
        self.item(part, control)
    }

    /// Keyed, so that focus stays on a page whose neighbors change. Focus on a page that leaves
    /// the list, such as when the app has fewer pages, returns to the list's current page.
    fn item(&self, part: &str, control: El) -> El {
        el().key(self.keys.part(&format!("item/{part}")))
            .role("listitem")
            .focus_return(self.keys.part("list"))
            .child(control.key(self.keys.part(part)))
    }

    fn gap_item(&self, s: &S, side: GapSide) -> El {
        let part = match side {
            GapSide::Start => "gap/start",
            GapSide::End => "gap/end",
        };
        el().key(self.keys.part(part))
            .a11y_hidden()
            .inert()
            .child((self.gap)(s, &side))
    }

    /// The button or link that leads from `page` to `to`, or nowhere. One that does nothing keeps
    /// a press handler: without one, Return on it presses the window's default button.
    fn control(&self, s: &S, look: El, to: Option<usize>, page: usize) -> El {
        let to = to.filter(|_| !self.disabled);
        let control = look
            .focusable(true)
            .press_on_return()
            .aria_disabled(to.is_none());
        match (&self.href, to) {
            (Some(href), Some(to)) => control.href(href(s, to)),
            (Some(_), None) => control
                .role("link")
                .tab_index(-1)
                .on_press(|_: &mut S, _: &mut Tx| {}),
            (None, to) => {
                let goes = self.change.clone().zip(to.filter(|&to| to != page));
                control
                    .role("button")
                    .on_press(move |s: &mut S, tx: &mut Tx| {
                        if let Some((change, to)) = &goes {
                            change(s, *to, tx);
                        }
                    })
            }
        }
    }
}
