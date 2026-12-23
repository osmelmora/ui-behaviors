use std::borrow::Cow;
use std::fmt::Display;
use std::rc::Rc;

use rune::{Cx, El, KeyEvent, Tx, col, row, text};
use ui_behaviors::tabs::Outcome;
use ui_behaviors::{Collection, Effect, LayoutDirection, Orientation, Tabs as State};

use crate::keys::{self, Keys, rune_dir};
use crate::lens::Lens;

/// One tab, for the kit's tab renderer. The kit returns the tab's `El` with its visuals; the
/// adapter then adds key, role, label, selected and disabled state, position, focus and
/// handlers to it, so the kit sets none of those. Rune paints the focus ring.
#[non_exhaustive]
pub struct TabView<'a, K> {
    /// The tab's place in the strip, from 0.
    pub index: usize,
    /// The tab's key.
    pub key: &'a K,
    /// Its label. The adapter already sets it as the tab's accessible name.
    pub label: Cow<'a, str>,
    /// This tab's panel is the one showing.
    pub selected: bool,
    /// It takes focus from the keyboard and is never selected.
    pub disabled: bool,
}

/// The selected tab's panel content, as the app builds it. Rune can't tell the adapter what
/// inside an element takes focus, so the app says, and that decides the Tab order after the
/// tabs.
pub enum Panel {
    /// Nothing inside takes focus: the panel itself is the next Tab stop after the tabs, so a
    /// keyboard user reaches the content, with or without Full Keyboard Access.
    Static(El),
    /// Something inside takes focus: Tab goes from the tabs straight to the first such
    /// control, and the panel is no stop of its own. Tab reaches that control only if Rune
    /// keeps it in the Tab order under the user's keyboard-access setting. With Full Keyboard
    /// Access off, that means inputs and controls with a key handler.
    Interactive(El),
}

/// The tabs' two parts, each already wired, for the kit to place and style. Place `panel`
/// after `list` in the tree: Tab goes from the tabs to the panel in tree order. Size, scroll
/// and paint either by chaining on it (`list.w(200.0).scroll_x()`); a scrolling strip must be
/// `list` itself, the element selections scroll within. The tabs sit in a group of the
/// adapter's inside `list`, so spacing between tabs belongs to the tab's own look (a margin),
/// not to `list.gap(..)`. Don't re-key either part.
#[non_exhaustive]
pub struct TabsParts {
    /// The `tablist`: a `row` (horizontal) or `col` (vertical) laid out in the `dir` the view
    /// was given, around the tabs.
    pub list: El,
    /// The selected tab's `tabpanel`, named by its tab. `None` only while no tab is enabled.
    pub panel: Option<El>,
}

type TabRender<S, K> = Rc<dyn for<'a> Fn(&S, &TabView<'a, K>) -> El>;
type OnChange<S, K> = Rc<dyn Fn(&mut S, K, &mut Tx)>;

/// Tabs over the rows `C` in the app's root state `S`, its state a [`ui_behaviors::Tabs`] the
/// app stores. A cheap descriptor: build it where needed, in `view` and in a handler that
/// selects a tab.
///
/// Every tab is mounted and takes real focus; the selected one is the strip's one Tab stop.
/// A key with a modifier, Shift+letter included, reaches the app untouched. A key move reveals
/// the tab it lands on within a scrolling strip, and the strip within a scrolling page around
/// it. In a strip that doesn't scroll, it reveals the tab within the page.
///
/// A pointer press on a disabled tab leaves focus where it was and selects nothing; the arrows
/// still focus it.
///
/// Only the selected tab's panel is mounted, keyed per tab, and named by a copy of its tab's
/// words.
pub struct Tabs<S, C: Collection + ?Sized> {
    wiring: Wiring<S, C>,
    render: TabRender<S, C::Key>,
}

struct Wiring<S, C: Collection + ?Sized> {
    keys: Keys,
    lens: Lens<S, C, State<C::Key>>,
    change: Option<OnChange<S, C::Key>>,
}

impl<S, C: Collection + ?Sized> Clone for Wiring<S, C> {
    fn clone(&self) -> Self {
        Wiring {
            keys: self.keys,
            lens: self.lens,
            change: self.change.clone(),
        }
    }
}

impl<S: 'static, C> Tabs<S, C>
where
    C: Collection + ?Sized + 'static,
    C::Key: Display + 'static,
{
    /// `scope` keys the tab list and prefixes its tabs' and panels' keys; unique in the
    /// window.
    pub fn new(scope: &'static str, lens: Lens<S, C, State<C::Key>>) -> Self {
        Tabs {
            wiring: Wiring {
                keys: Keys::new(scope),
                lens,
                change: None,
            },
            render: Rc::new(|_, tab| text(tab.label.to_string())),
        }
    }

    /// The kit's visuals for one tab. It paints [`TabView::selected`] and
    /// [`TabView::disabled`]. Default: the label as text.
    pub fn tab(mut self, render: impl Fn(&S, &TabView<'_, C::Key>) -> El + 'static) -> Self {
        self.render = Rc::new(render);
        self
    }

    /// Called with the newly selected tab when the user changes the selection: a key or a
    /// press, after the state changed. Not called for [`Tabs::select`], so selecting from the
    /// callback can't echo, nor when the app removes or disables the selected tab and the
    /// selection falls back ([`ui_behaviors::Tabs::selected`]).
    pub fn on_change(mut self, change: impl Fn(&mut S, C::Key, &mut Tx) + 'static) -> Self {
        self.wiring.change = Some(Rc::new(change));
        self
    }

    /// The tab list named `name`, and the selected tab's panel holding what `panel` builds
    /// for that tab's key. `panel` runs once, only when a tab is selected, so it may borrow
    /// the view's locals (a [`Layer`](crate::Layer) for a select inside the panel). `dir` is
    /// the window's layout direction, [`Layer::direction`](crate::Layer::direction) where
    /// there is a layer: the list is laid out in it and its arrows read by it, so the two
    /// can't disagree. `cx` pins `S` to the view's root state, and tells whether the strip
    /// scrolled its tabs when last laid out.
    pub fn view(
        &self,
        s: &S,
        cx: &Cx<S>,
        name: &str,
        dir: LayoutDirection,
        panel: impl FnOnce(&C::Key) -> Panel,
    ) -> TabsParts {
        let (rows, state) = (self.wiring.lens.read)(s);
        let selected = state.selected(rows);
        let axis = || match state.orientation() {
            Orientation::Horizontal => row(),
            Orientation::Vertical => col(),
        };
        let laid = Laid {
            dir,
            clips_its_tabs: clips_its_tabs(cx, self.wiring.keys, rows, state.orientation()),
        };
        let tabs = (0..rows.len()).map(|i| self.tab_element(s, rows, i, selected, laid));
        let list = axis()
            .key(self.wiring.keys.owner())
            .role("tablist")
            .label(name)
            .orientation(match state.orientation() {
                Orientation::Horizontal => rune::Orientation::Horizontal,
                Orientation::Vertical => rune::Orientation::Vertical,
            })
            .dir(rune_dir(dir))
            .child(axis().role("presentation").focus_group().children(tabs));
        let panel = selected.map(|i| {
            let key = rows.key(i);
            let content = panel(&key);
            panel_element::<S, _>(self.wiring.keys, &key, content)
        });
        TabsParts { list, panel }
    }

    /// The app selects the tab holding `key`: a shortcut, a link, a restored session. Call it
    /// from a handler. A scrolling strip scrolls the tab into view and a page around it stays
    /// put; focus doesn't move, and [`Tabs::on_change`] isn't called. Returns whether the
    /// selection changed. A disabled or absent tab is refused.
    pub fn select(&self, s: &mut S, key: C::Key, tx: &mut Tx) -> bool {
        let (rows, state) = (self.wiring.lens.split)(s);
        let out = state.select(rows, &key);
        carry(tx, self.wiring.keys, out.effects, false);
        out.changed.is_some()
    }

    /// One tab: the kit's look, focusable, and `aria_disabled` when disabled. Rune's
    /// `disabled` would take it out of focus, so a disabled tab reads as disabled and is still
    /// visited by the arrows. A disabled tab keeps focus where it was on a pointer press
    /// instead.
    fn tab_element(
        &self,
        s: &S,
        rows: &C,
        index: usize,
        selected: Option<usize>,
        laid: Laid,
    ) -> El {
        let key = rows.key(index);
        let view = TabView {
            index,
            key: &key,
            label: rows.label(index),
            selected: selected == Some(index),
            disabled: rows.disabled(index),
        };
        let tab = (self.render)(s, &view)
            .key(self.wiring.keys.tab(&key))
            .role("tab")
            .label(view.label.to_string())
            // A disabled tab still takes focus (APG), so it's only `aria_disabled`.
            .focusable(true)
            .aria_disabled(view.disabled)
            .focus_selected(view.selected)
            .position_in_set(index + 1, rows.len())
            // Only the selected tab's panel is mounted, and Rune leaves out the others.
            .controls(self.wiring.keys.panel(&key));
        let disabled = view.disabled;
        let on = key.clone();
        let wiring = self.wiring.clone();
        let tab = tab.on_key(keys::shows_ring(
            move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| wiring.key(s, &on, ev, tx, laid),
        ));
        if disabled {
            return tab.keeps_text_selection();
        }
        let wiring = self.wiring.clone();
        tab.on_press(move |s: &mut S, tx: &mut Tx| wiring.press(s, &key, tx))
    }
}

impl<S: 'static, C> Wiring<S, C>
where
    C: Collection + ?Sized + 'static,
    C::Key: Display + 'static,
{
    fn key(&self, s: &mut S, on: &C::Key, ev: &KeyEvent, tx: &mut Tx, laid: Laid) -> bool {
        let Some(press) = keys::press(ev, tx) else {
            return false;
        };
        let (rows, state) = (self.lens.split)(s);
        let out = state.on_key(rows, on, &press, laid.dir);
        self.carry_out_call_back_handled(s, tx, out, laid.clips_its_tabs)
    }

    fn press(&self, s: &mut S, on: &C::Key, tx: &mut Tx) {
        let (rows, state) = (self.lens.split)(s);
        let out = state.select(rows, on);
        self.carry_out_call_back_handled(s, tx, out, false);
    }

    fn carry_out_call_back_handled(
        &self,
        s: &mut S,
        tx: &mut Tx,
        out: Outcome<C::Key>,
        clips_its_tabs: bool,
    ) -> bool {
        carry(tx, self.keys, out.effects, clips_its_tabs);
        if let (Some(change), Some(key)) = (&self.change, out.changed) {
            change(s, key, tx);
        }
        out.handled
    }
}

/// How the view laid the strip out, for its tabs' key handlers.
#[derive(Clone, Copy)]
struct Laid {
    dir: LayoutDirection,
    clips_its_tabs: bool,
}

/// Whether the list, as last laid out, is shorter along `orientation` than its tabs' span, so
/// it scrolls them. A view reads the tabs unscrolled.
fn clips_its_tabs<S, C>(cx: &Cx<S>, keys: Keys, rows: &C, orientation: Orientation) -> bool
where
    C: Collection + ?Sized,
    C::Key: Display,
{
    let Some(last) = rows.len().checked_sub(1) else {
        return false;
    };
    let (start, size) = match orientation {
        Orientation::Horizontal => (0, 2),
        Orientation::Vertical => (1, 3),
    };
    let first = cx.layout(&keys.tab(&rows.key(0)));
    let last = cx.layout(&keys.tab(&rows.key(last)));
    let (Some(list), Some(first), Some(last)) = (cx.layout(keys.owner()), first, last) else {
        return false;
    };
    let span =
        (first[start] + first[size]).max(last[start] + last[size]) - first[start].min(last[start]);
    span > list[size] + 0.5
}

fn carry<K: Display>(tx: &mut Tx, keys: Keys, effects: Vec<Effect<K>>, clips_its_tabs: bool) {
    let focus_moves = effects
        .iter()
        .any(|effect| matches!(effect, Effect::Focus { .. }));
    for effect in effects {
        match effect {
            Effect::Focus { target, visible } => tx.focus(keys.tab(&target), visible),
            Effect::Reveal { target } => {
                // Scoped, Rune scrolls only the strip, if it scrolls, and the page stays put. A
                // focus move also shows the tab in the page: a strip that clips its tabs is
                // revealed there whole, and one that doesn't has the tab itself revealed, since
                // revealing a strip taller than the page could scroll the tab off it.
                tx.scroll_into_view_in(keys.owner(), keys.tab(&target));
                if focus_moves {
                    match clips_its_tabs {
                        true => tx.scroll_into_view(keys.owner()),
                        false => tx.scroll_into_view(keys.tab(&target)),
                    }
                }
            }
            _ => {}
        }
    }
}

/// A static panel carries a key handler that takes no key, so it stays a Tab stop with Full
/// Keyboard Access off.
fn panel_element<S: 'static, K: Display>(keys: Keys, tab: &K, content: Panel) -> El {
    let panel = col()
        .key(keys.panel(tab))
        .role("tabpanel")
        .labelled_by(keys.tab(tab));
    match content {
        Panel::Static(content) => panel
            .focusable(true)
            .on_key(|_: &mut S, _: &KeyEvent, _: &mut Tx| false)
            .child(content),
        Panel::Interactive(content) => panel.child(content),
    }
}
