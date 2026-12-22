use std::borrow::Cow;
use std::fmt::Display;
use std::rc::Rc;

use rune::{Cx, El, KeyEvent, LiveRegion, Tx, col, el};
use ui_behaviors::accordion::Toggle;
use ui_behaviors::{Accordion as State, Collection, RowKind};

use crate::disclosure;
use crate::keys::{self, Keys};
use crate::lens::Lens;

/// One section's header, for the kit's header renderer. The kit returns the header's `El` with
/// its visuals (the label and a chevron); the adapter then adds key, role, name, expanded and
/// disabled state, the panel it controls, focus and handlers to it, so the kit sets none of
/// those. Rune paints the focus ring.
#[non_exhaustive]
pub struct SectionView<'a, K> {
    /// The section's place among the rows, from 0.
    pub index: usize,
    /// The section's key.
    pub key: &'a K,
    /// Its label. The adapter already sets it as the header's accessible name.
    pub label: Cow<'a, str>,
    /// Its panel shows.
    pub expanded: bool,
    /// The app's rows disable it: it takes focus, and no press toggles it.
    pub disabled: bool,
    /// It is expanded and no press can collapse it
    /// ([`ui_behaviors::Accordion::locked`]). Its header reads as disabled, though the kit may
    /// paint it as enabled.
    pub locked: bool,
}

/// One section's two parts, each already wired, for the kit to place and style. Place `panel`
/// right after `header` in the tree: Tab goes from a header into its panel in tree order. Give
/// any element the kit wraps a section in a key of its own: through an unkeyed one, focus
/// leaves a header when a panel above it unmounts.
#[non_exhaustive]
pub struct SectionParts {
    /// The header: its button inside a `heading` of the accordion's level, or the button alone
    /// when there is no heading level.
    pub header: El,
    /// The expanded section's panel, a `region` named by its header, holding what the app built
    /// for it. `None` while the section is collapsed: a collapsed panel isn't mounted.
    pub panel: Option<El>,
}

type HeaderRender<S, K> = Rc<dyn for<'a> Fn(&S, &SectionView<'a, K>) -> El>;
type OnChange<S, K> = Rc<dyn Fn(&mut S, K, bool, &mut Tx)>;

/// An accordion over the rows `C` in the app's root state `S`, its state a
/// [`ui_behaviors::Accordion`] the app stores. A cheap descriptor: build it where needed.
///
/// Every [`RowKind::Choice`] row is a section. A group header or a separator row is none: the
/// accordion leaves it out, since the APG Accordion pattern has no such row and the adapter
/// can't pick its look. Every header is a button that takes real focus and is a Tab stop,
/// disabled ones included. Enter, Space, a pointer press and assistive technology's Click,
/// Expand and Collapse toggle its section, by the rules of
/// [`ui_behaviors::Accordion::press`]. Every other key reaches the app untouched. A pointer
/// press focuses the header, and an assistive action leaves focus where it is. When a panel
/// that holds focus closes, focus returns to its header, as in vercel's accordion.
///
/// A header controls its panel only while the panel shows: Rune names no element that isn't
/// mounted, and a collapsed panel isn't, as in vercel's accordion.
///
/// A collapsible is an accordion of one section with no heading level: one row, a
/// [`ui_behaviors::accordion::Mode::Multiple`] state, and [`Accordion::heading_level`] `None`.
pub struct Accordion<S, C: Collection + ?Sized> {
    wiring: Wiring<S, C>,
    render: HeaderRender<S, C::Key>,
    level: Option<u32>,
}

struct Wiring<S, C: Collection + ?Sized> {
    keys: Keys,
    lens: Lens<S, C, State<C::Key>>,
    change: Option<OnChange<S, C::Key>>,
    says_disclosure: bool,
}

impl<S, C: Collection + ?Sized> Clone for Wiring<S, C> {
    fn clone(&self) -> Self {
        Wiring {
            keys: self.keys,
            lens: self.lens,
            change: self.change.clone(),
            says_disclosure: self.says_disclosure,
        }
    }
}

impl<S: 'static, C> Accordion<S, C>
where
    C: Collection + ?Sized + 'static,
    C::Key: Display + 'static,
{
    /// `scope` prefixes the headers' and panels' keys; unique in the window. Headers sit in
    /// level 3 headings, as vercel's do, until [`Accordion::heading_level`] says otherwise.
    pub fn new(scope: &'static str, lens: Lens<S, C, State<C::Key>>) -> Self {
        Accordion {
            wiring: Wiring {
                keys: Keys::new(scope),
                lens,
                change: None,
                says_disclosure: disclosure::SAID_BY_DEFAULT,
            },
            render: Rc::new(|_, section| rune::text(section.label.to_string())),
            level: Some(3),
        }
    }

    /// The kit's visuals for one header. It paints [`SectionView::expanded`],
    /// [`SectionView::disabled`] and [`SectionView::locked`]. Default: the label as text.
    pub fn header(mut self, render: impl Fn(&S, &SectionView<'_, C::Key>) -> El + 'static) -> Self {
        self.render = Rc::new(render);
        self
    }

    /// The level of the heading around each header button: one that fits the page's outline.
    /// `None` leaves the button with no heading, for a collapsible.
    pub fn heading_level(mut self, level: Option<u32>) -> Self {
        self.level = level;
        self
    }

    /// Called for each section whose state the user changed, with its key and whether it is
    /// expanded now: a key, a press or an assistive action, after the state changed. In single
    /// mode, a section that expanding another collapsed is called first. Not called when the
    /// app calls [`ui_behaviors::Accordion::set_expanded`].
    pub fn on_change(mut self, change: impl Fn(&mut S, C::Key, bool, &mut Tx) + 'static) -> Self {
        self.wiring.change = Some(Rc::new(change));
        self
    }

    /// Whether to say "Expanded" and "Collapsed" when the user turns a section. Default: on
    /// macOS only, whose AccessKit adapter exposes no expanded state; elsewhere the state
    /// itself is read. Fixtures set it to check the words on any platform.
    pub fn announce_disclosure(mut self, on: bool) -> Self {
        self.wiring.says_disclosure = on;
        self
    }

    /// Each section's header, and its panel holding what `panel` builds for the section's key
    /// while it is expanded. `panel` runs once per expanded section, in row order. `cx` pins `S`
    /// to the view's root state.
    pub fn view(
        &self,
        s: &S,
        _cx: &Cx<S>,
        mut panel: impl FnMut(&C::Key) -> El,
    ) -> Vec<SectionParts> {
        let (rows, state) = (self.wiring.lens.read)(s);
        let keys = self.wiring.keys;
        (0..rows.len())
            .filter(|&index| rows.row_kind(index) == RowKind::Choice)
            .map(|index| {
                let key = rows.key(index);
                let view = SectionView {
                    index,
                    key: &key,
                    label: rows.label(index),
                    expanded: state.is_expanded(&key),
                    disabled: rows.disabled(index),
                    locked: state.locked(&key),
                };
                let header = self.header_element(s, &view);
                let panel = view.expanded.then(|| {
                    col()
                        .key(keys.panel(&key))
                        .role("region")
                        .labelled_by(keys.header(&key))
                        .focus_return(keys.header(&key))
                        .child(panel(&key))
                });
                SectionParts { header, panel }
            })
            .collect()
    }

    fn header_element(&self, s: &S, view: &SectionView<'_, C::Key>) -> El {
        let keys = self.wiring.keys;
        let key = view.key.clone();
        let button = (self.render)(s, view)
            .key(keys.header(&key))
            .role("button")
            .label(view.label.to_string())
            .focusable(true)
            .expanded(view.expanded)
            .aria_disabled(view.disabled || view.locked)
            // Rune leaves the panel out while it isn't mounted.
            .controls(keys.panel(&key));
        let on = key.clone();
        let wiring = self.wiring.clone();
        let button = button.on_key(keys::shows_ring(
            move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| wiring.key(s, &on, ev, tx),
        ));
        let wiring = self.wiring.clone();
        let button = button.on_press(move |s: &mut S, tx: &mut Tx| wiring.press(s, &key, tx));
        match self.level {
            // Keyed, so focus stays on its button when a panel above it unmounts.
            Some(level) => el()
                .key(keys.heading(view.key))
                .role("heading")
                .level(level)
                .child(button),
            None => button,
        }
    }
}

impl<S: 'static, C> Wiring<S, C>
where
    C: Collection + ?Sized + 'static,
    C::Key: Display + 'static,
{
    fn key(&self, s: &mut S, on: &C::Key, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(press) = keys::press(ev, tx) else {
            return false;
        };
        let (rows, state) = (self.lens.split)(s);
        let out = state.on_key(rows, on, &press);
        self.carry_out(s, out.toggled, tx);
        out.handled
    }

    fn press(&self, s: &mut S, on: &C::Key, tx: &mut Tx) {
        let (rows, state) = (self.lens.split)(s);
        let toggled = state.press(rows, on);
        self.carry_out(s, toggled, tx);
    }

    fn carry_out(&self, s: &mut S, toggled: Option<Toggle<C::Key>>, tx: &mut Tx) {
        let Some(toggled) = toggled else {
            return;
        };
        if self.says_disclosure {
            tx.announce(disclosure::words(toggled.expanded), LiveRegion::Polite);
        }
        let Some(change) = &self.change else {
            return;
        };
        if let Some(collapsed) = toggled.collapsed {
            change(s, collapsed, false, tx);
        }
        change(s, toggled.key, toggled.expanded, tx);
    }
}
