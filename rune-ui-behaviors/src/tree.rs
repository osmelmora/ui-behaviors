use std::borrow::Cow;
use std::fmt::{Debug, Display};
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use rune::{Cx, El, GrowthSpec, KeyEvent, LiveRegion, ScrollSpec, Tx, col, el};
use ui_behaviors::tree::{
    Announce, Disclosure, Input, LoadId, LoadRequest, Loaded, Outcome, Outline, PressedBy, Refused,
    Rows, Tree as State,
};
use ui_behaviors::{Coverage, LayoutDirection, TypeaheadPolicy};

use crate::disclosure;
use crate::keys::{self, Keys, rune_dir};
use crate::lens::Lens;
use crate::row;
use crate::r#virtual::{InView, RowHeight};

/// A tree's state, stored by the app: the pure [`ui_behaviors::Tree`] and what the adapter tracks
/// for virtual rows. Drive changes through [`Tree::apply`](crate::Tree::apply) and
/// [`Tree::complete_load`](crate::Tree::complete_load), so the tree is read-only from here.
#[derive(Clone, Debug)]
pub struct TreeState<K> {
    tree: State<K>,
    in_view: InView,
    /// The clock of the last poll the tree judged, and the commits Rune had started by then.
    polled: Option<crate::layer::Judged>,
}

impl<K> TreeState<K> {
    /// Wraps `tree` for a fresh [`Tree`](crate::Tree). On a mounted tree, use
    /// [`TreeState::set_expand_on_press`], [`TreeState::set_typeahead`] or [`TreeState::replace`]
    /// so the adapter keeps what it knows is in view.
    pub fn new(tree: State<K>) -> Self {
        TreeState {
            tree,
            in_view: InView::default(),
            polled: None,
        }
    }

    /// The pure [`ui_behaviors::Tree`], read-only: selection, expanded branches, rows and
    /// typeahead. Drive changes through [`Tree::apply`](crate::Tree::apply) and
    /// [`Tree::complete_load`](crate::Tree::complete_load).
    pub fn tree(&self) -> &State<K> {
        &self.tree
    }

    /// Replaces the pure [`ui_behaviors::Tree`] while keeping what the adapter knows is in view,
    /// for switching selection mode or resetting a mounted tree in place.
    pub fn replace(&mut self, tree: State<K>) {
        self.tree = tree;
    }
}

impl<K: Clone + Eq + Hash + Debug> TreeState<K> {
    /// Changes whether Enter and a press toggle a branch, after selecting it.
    pub fn set_expand_on_press(&mut self, on: bool) {
        self.tree.set_expand_on_press(on);
    }

    /// Changes how printable text searches the visible rows, clearing any live query.
    pub fn set_typeahead(&mut self, policy: TypeaheadPolicy) {
        self.tree.set_typeahead(policy);
    }
}

impl<K> From<State<K>> for TreeState<K> {
    fn from(tree: State<K>) -> Self {
        TreeState::new(tree)
    }
}

/// One row, for the kit's row renderer. The kit returns the row's visuals (indent by `level`,
/// a chevron, a checkbox, an icon, the label); the adapter puts them on the row's pointer
/// surface inside the accessible row, which carries key, role, name, level, expanded,
/// selected, checked, disabled and busy, so the kit sets none of those.
#[non_exhaustive]
pub struct TreeRowView<'a, K> {
    /// The row's place among the rows that show, from 0.
    pub index: usize,
    /// The row's key in the outline.
    pub key: &'a K,
    /// Its label. The adapter already sets it as the row's accessible name.
    pub label: Cow<'a, str>,
    /// 1 at the top level.
    pub level: u32,
    /// Leaf, collapsed, expanded, loading or failed: what the indicator shows.
    pub disclosure: Disclosure,
    /// The row is selected. Never true for a disabled row.
    pub selected: bool,
    /// The active descendant: paint it as focused. Rune paints no ring on a row.
    pub active: bool,
    /// The outline disables it: it takes focus, and nothing selects, expands or activates it.
    pub disabled: bool,
    /// Its checkbox, `None` without [`ui_behaviors::Tree::with_checkboxes`]. Draw
    /// [`Coverage::All`] checked, [`Coverage::Partial`] mixed and [`Coverage::None`] unchecked.
    pub checked: Option<Coverage>,
    indicator: &'a dyn Fn(El) -> El,
    checkbox: &'a dyn Fn(El) -> El,
}

impl<K> TreeRowView<'_, K> {
    /// Wires the kit's disclosure indicator (a chevron): a press on it toggles the row, deeply
    /// with Alt, and selects nothing. Assistive technology reads `expanded` on the row and
    /// never meets the indicator. On a leaf it adds no press of its own: a press there is the
    /// row's press.
    pub fn indicator(&self, look: El) -> El {
        (self.indicator)(look)
    }

    /// Wires the kit's checkbox. A press on it makes the row active, focuses the tree, and
    /// checks or unchecks the row and every leaf under it. It selects nothing and runs no
    /// action. Assistive technology reads `checked` on the row and never meets the box. In a
    /// tree without checkboxes it adds no press of its own, and a press there is the row's.
    pub fn checkbox(&self, look: El) -> El {
        (self.checkbox)(look)
    }
}

type TreeRender<S, K> = Rc<dyn for<'a> Fn(&S, &TreeRowView<'a, K>) -> El>;
type OnLoad<S, K> = Rc<dyn Fn(&mut S, LoadRequest<K>, &mut Tx)>;
type OnAction<S, K> = Rc<dyn Fn(&mut S, K, &mut Tx)>;

/// A tree view over the outline `O` in the app's root state `S`, its state a [`TreeState`] the
/// app stores. A cheap descriptor: build it where needed, in `view`, in `poll`, and in a
/// handler that reveals a row or ends a load.
///
/// One Tab stop with `active_descendant` over `virtual_rows`, for any size: `ui-behaviors` owns
/// every key, rows are not focusable, and only the rows in view are mounted. Tab enters on the
/// first selected visible row, else the first row. Every row, the active one scrolled away
/// included, reads its place among its siblings and their count. AccessKit's macOS adapter
/// passes no set size on, so VoiceOver doesn't say it; Rune's Windows and Linux adapters do. A
/// press with ⌘ toggles a row's selection on macOS, where Control-click is the context menu's
/// gesture; elsewhere a press with Control does. With checkboxes each row carries `checked`,
/// `unchecked` or `mixed`. AccessKit's macOS adapter reports a mixed row's value as checked.
pub struct Tree<S, O: Outline + ?Sized> {
    wiring: Wiring<S, O>,
    row_height: RowHeight,
    render: TreeRender<S, O::Key>,
}

struct Wiring<S, O: Outline + ?Sized> {
    keys: Keys,
    lens: Lens<S, O, TreeState<O::Key>>,
    on_load: Option<OnLoad<S, O::Key>>,
    on_action: Option<OnAction<S, O::Key>>,
    says_disclosure: bool,
}

impl<S, O: Outline + ?Sized> Clone for Wiring<S, O> {
    fn clone(&self) -> Self {
        Wiring {
            keys: self.keys,
            lens: self.lens,
            on_load: self.on_load.clone(),
            on_action: self.on_action.clone(),
            says_disclosure: self.says_disclosure,
        }
    }
}

impl<S: 'static, O> Tree<S, O>
where
    O: Outline + ?Sized + 'static,
    O::Key: Display + 'static,
{
    /// `scope` keys the tree element and prefixes its rows' keys; unique in the window.
    pub fn new(
        scope: &'static str,
        lens: Lens<S, O, TreeState<O::Key>>,
        row_height: RowHeight,
    ) -> Self {
        Tree {
            wiring: Wiring {
                keys: Keys::new(scope),
                lens,
                on_load: None,
                on_action: None,
                says_disclosure: disclosure::SAID_BY_DEFAULT,
            },
            row_height,
            render: Rc::new(|_, row| rune::text(row.label.to_string())),
        }
    }

    /// The kit's visuals for one row, `row_height` tall. Default: the label as text.
    pub fn row(mut self, render: impl Fn(&S, &TreeRowView<'_, O::Key>) -> El + 'static) -> Self {
        self.render = Rc::new(render);
        self
    }

    /// Called when an expand needs a branch's children
    /// ([`ui_behaviors::tree::Kind::Unloaded`]). Start the I/O here, and hand its result to
    /// [`Tree::complete_load`]. Without one, such a branch fails at once.
    pub fn on_load(
        mut self,
        load: impl Fn(&mut S, LoadRequest<O::Key>, &mut Tx) + 'static,
    ) -> Self {
        self.wiring.on_load = Some(Rc::new(load));
        self
    }

    /// Called with the enabled row Enter or a press activated, after its selection and
    /// expansion changed.
    pub fn on_action(mut self, action: impl Fn(&mut S, O::Key, &mut Tx) + 'static) -> Self {
        self.wiring.on_action = Some(Rc::new(action));
        self
    }

    /// Whether to say "Expanded" and "Collapsed" when the active row turns. Default: on macOS
    /// only, whose AccessKit adapter exposes no expanded state; elsewhere the state itself is
    /// read. Fixtures set it to check the words on any platform.
    pub fn announce_disclosure(mut self, on: bool) -> Self {
        self.wiring.says_disclosure = on;
        self
    }

    /// The tree element: `host` (the kit's sized container) as its scroll viewport, with the
    /// tree's role, name, focus, keys and rows. `dir` is the window's layout direction: rows
    /// are laid out in it and Right and Left read by it. `cx` pins `S` to the view's root.
    pub fn view(&self, s: &S, _cx: &Cx<S>, host: El, name: &str, dir: LayoutDirection) -> El {
        let (outline, state) = (self.wiring.lens.read)(s);
        let keys = self.wiring.keys;
        let height = self.row_height.points();
        let rows = Rc::new(state.tree.rows(outline));
        let selects = state.tree.selects();
        let active = rows.active();
        let active_key = active.and_then(|i| rows.get(i)).map(|r| r.key().clone());
        let pinned = active.filter(|&i| state.in_view.out_of_view(i));
        let descendant = active_key.as_ref().map(|key| match pinned {
            Some(_) => keys.pinned_option(key),
            None => keys.row(key),
        });
        let build = {
            let (rows, wiring, render) = (rows.clone(), self.wiring.clone(), self.render.clone());
            Rc::new(move |s: &S, i: usize| {
                row_element(&wiring, &render, s, &rows, i, height, selects)
            })
        };
        let pinned_row = pinned.map(|i| {
            build(s, i)
                .key(keys.pinned_option(rows.get(i).expect("active row").key()))
                .w_full()
                .absolute(0.0, i as f32 * height)
        });
        let stack = {
            let (key_rows, slot_rows, build) = (rows.clone(), rows.clone(), build.clone());
            let lens = self.wiring.lens;
            col()
                .w_full()
                .growth(GrowthSpec::default())
                .virtual_rows(
                    rows.len(),
                    height,
                    move |_: &S, i| Cow::Owned(keys.row(key_rows.get(i).expect("row").key())),
                    move |s: &S, i| {
                        if pinned == Some(i) {
                            el().w_full().h(height).a11y_hidden()
                        } else {
                            build(s, i)
                        }
                    },
                )
                .virtual_overscan(row::OVERSCAN, row::OVERSCAN_EDGE)
                .virtual_rows_version(KeyOrder(&slot_rows))
                .on_visible_rows(move |s: &mut S, visible| {
                    let (_, state) = (lens.split)(s);
                    state.in_view.record_and_report_crossing(visible, active)
                })
        };
        let wiring = self.wiring.clone();
        let lens = self.wiring.lens;
        let mut host = host
            .key(keys.owner())
            .role("tree")
            .label(name)
            .multiselectable(state.tree.is_multiple())
            .dir(rune_dir(dir))
            .focusable(true)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .on_key(keys::shows_ring(
                move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| wiring.key(s, ev, tx, dir),
            ))
            // Rune reports every leave, even one a re-entry follows in the same frame, which
            // the poll would never see. The poll after it settles the row focus came back to.
            .on_focus_change(move |s: &mut S, focused, tx: &mut Tx| {
                if !focused {
                    (lens.split)(s).1.tree.focus_left();
                }
                tx.wake_at(tx.clock());
            })
            .child(
                col()
                    .w_full()
                    .instant_changes()
                    .child(stack)
                    .children(pinned_row),
            );
        // A focus group only so Rune reads unselected rows as unselected; none mode reads no
        // selected state at all. The host is the focused node, so core navigation never runs.
        if selects {
            host = host.focus_group();
        }
        match descendant {
            Some(key) => host.active_descendant(key),
            None => host,
        }
    }

    /// The app's input: [`Input::SetSelection`], [`Input::Reveal`], [`Input::Expand`] or
    /// [`Input::Collapse`] (and [`Input::Press`] or [`Input::Disclose`], which also move focus
    /// and may toggle a branch or call [`Tree::on_action`]). For finished loads, use
    /// [`Tree::complete_load`] instead of [`Input::Finish`]. Carries out focus, scrolling,
    /// announcements, new loads and any action, as a key would. Whether the tree changed.
    pub fn apply(&self, s: &mut S, input: Input<O::Key>, tx: &mut Tx) -> bool {
        self.wiring.apply(s, input, tx)
    }

    /// The app's loader for load `id` ended with `result`. Only while the load is current and
    /// its branch is held and enabled does `install` run, once, to list the children in the
    /// app's data as it is now; then the tree opens the branch. A stale, duplicate, revoked,
    /// removed or disabled branch's result never reaches `install`. An `Err` says "Couldn't
    /// load" and the next explicit expand loads again. Whether the tree changed.
    pub fn complete_load<T, E>(
        &self,
        s: &mut S,
        id: LoadId,
        result: Result<T, E>,
        install: impl FnOnce(&mut S, &O::Key, T),
        tx: &mut Tx,
    ) -> bool {
        let (outline, state) = (self.wiring.lens.split)(s);
        let load = match state.tree.accepts(outline, id) {
            Ok(load) => load,
            Err(Refused::Stale) => return false,
            Err(Refused::Revoked) => return true,
        };
        let result = match result {
            Ok(children) => {
                install(s, load.key(), children);
                Loaded::Ok
            }
            Err(_) => Loaded::Failed,
        };
        self.wiring.apply(s, Input::Finish { load, result }, tx);
        true
    }

    /// Call from the app's one `poll` (with a [`Window`](crate::Window), through
    /// [`Window::poll_with`](crate::Window::poll_with)): clears an expired typeahead query and
    /// re-arms its wake; while focus is outside the tree, forgets the active row, so Tab
    /// enters on the first selected row; while it is inside, settles the active row
    /// ([`ui_behaviors::Tree::settle`]): the first poll after focus comes in stores the row it
    /// entered on, and later ones keep a row the app's data hid or removed recovered.
    /// O(depth), and one walk of the visible rows on entry. The host forgets the active row
    /// itself when focus leaves, so a re-entry in the same frame as the exit enters on the
    /// first selected row too. Whether state changed.
    pub fn poll(&self, s: &mut S, now: f64, tx: &mut Tx) -> bool {
        let owner = self.wiring.keys.owner();
        let (outline, state) = (self.wiring.lens.split)(s);
        // The tree judges the polls the window judges.
        if crate::layer::follows_up(state.polled, now, tx) {
            return false;
        }
        state.polled = Some(crate::layer::judged(now));
        let mut changed = state.tree.tick(now);
        changed |= if tx.focused() == Some(owner) {
            state.tree.settle(outline)
        } else {
            state.tree.focus_left()
        };
        if let Some(due) = state.tree.next_wake() {
            tx.wake_at(due);
        }
        changed
    }
}

fn row_element<S: 'static, O>(
    wiring: &Wiring<S, O>,
    render: &TreeRender<S, O::Key>,
    s: &S,
    rows: &Rows<O::Key>,
    index: usize,
    height: f32,
    selects: bool,
) -> El
where
    O: Outline + ?Sized + 'static,
    O::Key: Display + 'static,
{
    let (outline, _) = (wiring.lens.read)(s);
    let row = rows.get(index).expect("a visible row");
    let key = row.key().clone();
    let disclosure = row.disclosure();
    let indicator = {
        let (wiring, key) = (wiring.clone(), key.clone());
        move |look: El| {
            if disclosure == Disclosure::Leaf {
                return look;
            }
            let (wiring, key) = (wiring.clone(), key.clone());
            look.on_press(move |s: &mut S, tx: &mut Tx| {
                let deep = tx.mods().alt;
                let key = key.clone();
                wiring.apply(s, Input::Disclose { key, deep }, tx);
            })
        }
    };
    let checkbox = {
        let (wiring, key, checkable) = (wiring.clone(), key.clone(), row.checked().is_some());
        move |look: El| {
            if !checkable {
                return look;
            }
            let (wiring, key) = (wiring.clone(), key.clone());
            look.on_press(move |s: &mut S, tx: &mut Tx| {
                wiring.apply(s, Input::Check(key.clone()), tx);
            })
        }
    };
    let label = outline.label(&key);
    let view = TreeRowView {
        index,
        key: &key,
        label: label.clone(),
        level: row.level(),
        disclosure,
        selected: row.selected(),
        active: rows.active() == Some(index),
        disabled: row.disabled(),
        checked: row.checked(),
        indicator: &indicator,
        checkbox: &checkbox,
    };
    let look = render(s, &view);
    let surface = {
        let (wiring, key) = (wiring.clone(), key.clone());
        rune::row()
            .w_full()
            .h(height)
            .a11y_hidden()
            .on_press(move |s: &mut S, tx: &mut Tx| {
                let by = PressedBy::Pointer(keys::mods(tx.mods(), tx));
                let key = key.clone();
                wiring.apply(s, Input::Press { key, by }, tx);
            })
            .child(look)
    };
    let assistive = {
        let (wiring, key) = (wiring.clone(), key.clone());
        move |s: &mut S, tx: &mut Tx| {
            let key = key.clone();
            wiring.apply(
                s,
                Input::Press {
                    key,
                    by: PressedBy::Assistive,
                },
                tx,
            );
        }
    };
    let item = el()
        .key(wiring.keys.row(&key))
        .role("treeitem")
        .label(label.into_owned())
        .level(row.level())
        .position_in_set(row.position(), row.set_size())
        .w_full()
        .h(height)
        .child(surface);
    // Rune presses the surface inside a disabled row only when the row opts in. The row keeps no
    // press of its own then, so it offers assistive technology none.
    let mut item = match row.disabled() {
        true => item.aria_disabled(true).aria_disabled_pressable(true),
        false => item.on_press(assistive),
    };
    if let Some(open) = disclosure.expanded() {
        item = item.expanded(open);
    }
    if selects {
        item = item.focus_selected(row.selected());
    }
    item = match row.checked() {
        Some(Coverage::Partial) => item.checked_mixed(),
        Some(state) => item.checked(state == Coverage::All),
        None => item,
    };
    if disclosure.busy() {
        item = item.busy(true);
    }
    item
}

impl<S: 'static, O> Wiring<S, O>
where
    O: Outline + ?Sized + 'static,
    O::Key: Display + 'static,
{
    fn apply(&self, s: &mut S, input: Input<O::Key>, tx: &mut Tx) -> bool {
        let (outline, state) = (self.lens.split)(s);
        let out = state.tree.apply(outline, input);
        let changed = out.changes.any();
        self.carry_out(s, tx, out);
        changed
    }

    fn key(&self, s: &mut S, ev: &KeyEvent, tx: &mut Tx, dir: LayoutDirection) -> bool {
        let Some(press) = keys::press_with_control(ev, tx) else {
            return false;
        };
        let (outline, state) = (self.lens.split)(s);
        let out = state.tree.on_key(outline, &press, dir);
        if let Some(due) = state.tree.next_wake() {
            tx.wake_at(due);
        }
        let handled = out.handled;
        let idle = !out.changes.any()
            && !out.focus
            && out.reveal.is_none()
            && out.announce.is_empty()
            && out.loads.is_empty()
            && out.action.is_none();
        self.carry_out(s, tx, out);
        // Rune takes `live_only` back from a handler that passes a key on.
        if handled && idle {
            tx.live_only();
        }
        handled
    }

    fn carry_out(&self, s: &mut S, tx: &mut Tx, out: Outcome<O::Key>) {
        if out.focus {
            tx.focus(self.keys.owner(), false);
        }
        if let Some(key) = &out.reveal {
            tx.scroll_into_view_in(self.keys.owner(), self.keys.row(key));
        }
        // What the input says goes before its loads, but "Loading" waits for the loader: a load
        // that ends before its loader returns has said how it went.
        let (loading, said): (Vec<_>, Vec<_>) = out
            .announce
            .into_iter()
            .partition(|said| matches!(said, Announce::Loading(_)));
        self.say(s, tx, &said);
        for load in out.loads {
            match &self.on_load {
                Some(on_load) => on_load(s, load, tx),
                None => self.fail_unloadable(s, load, tx),
            }
        }
        let still_loading = |said: &Announce<O::Key>| {
            let Announce::Loading(key) = said else {
                return false;
            };
            let (outline, state) = (self.lens.read)(s);
            let rows = state.tree.rows(outline);
            let row = rows.index_of(key).and_then(|at| rows.get(at));
            row.is_some_and(|row| row.disclosure() == Disclosure::Loading)
        };
        let loading: Vec<_> = loading.into_iter().filter(still_loading).collect();
        self.say(s, tx, &loading);
        if let (Some(key), Some(on_action)) = (out.action, &self.on_action) {
            on_action(s, key, tx);
        }
    }

    fn say(&self, s: &S, tx: &mut Tx, said: &[Announce<O::Key>]) {
        let words: Vec<String> = said.iter().filter_map(|said| self.words(s, said)).collect();
        if !words.is_empty() {
            tx.announce(words.join(". "), LiveRegion::Polite);
        }
    }

    fn fail_unloadable(&self, s: &mut S, load: LoadRequest<O::Key>, tx: &mut Tx) {
        #[cfg(debug_assertions)]
        eprintln!(
            "rune-ui-behaviors: tree {:?} has an unloaded branch {:?} and no on_load",
            self.keys.owner(),
            load.key
        );
        let (outline, state) = (self.lens.split)(s);
        if let Ok(load) = state.tree.accepts(outline, load.id) {
            let out = state.tree.apply(
                outline,
                Input::Finish {
                    load,
                    result: Loaded::Failed,
                },
            );
            self.carry_out(s, tx, out);
        }
    }

    fn words(&self, s: &S, said: &Announce<O::Key>) -> Option<String> {
        let (outline, _) = (self.lens.read)(s);
        match said {
            Announce::SelectedCount(n) => Some(format!("{n} selected")),
            Announce::Expanded(_) => self.says_disclosure.then(|| disclosure::words(true).into()),
            Announce::Collapsed(_) => self
                .says_disclosure
                .then(|| disclosure::words(false).into()),
            Announce::Loading(_) => Some("Loading".to_owned()),
            Announce::LoadFailed(key) => Some(format!("Couldn't load {}", outline.label(key))),
            _ => None,
        }
    }
}

struct KeyOrder<'a, K>(&'a Rows<K>);

impl<K: Hash + Eq> Hash for KeyOrder<'_, K> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.len().hash(state);
        for row in self.0.iter() {
            row.key().hash(state);
        }
    }
}
