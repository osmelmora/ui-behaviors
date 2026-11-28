mod common;

use common::outline::{Files, Parsed, parse, shown};
use ui_behaviors::tree::{
    Announce, Input, LoadId, LoadRequest, Loaded, Outcome, PressedBy, Refused,
};
use ui_behaviors::{KeyName, KeyPress, LayoutDirection, Mods, Tree};

use KeyName::*;

const SIDEBAR: &str = "
Fruits+
  Apple
  Banana
  !Bitter melon
Vegetables+
  Leafy+
    Kale
    Chard
  Roots
    Beet
!Locked
  Key
Remote?
Empty/
Zucchini
";

const PLAIN: Mods = Mods {
    shift: false,
    primary: false,
    alt: false,
};
const SHIFT: Mods = Mods {
    shift: true,
    ..PLAIN
};
const PRIMARY: Mods = Mods {
    primary: true,
    ..PLAIN
};
const ALT: Mods = Mods { alt: true, ..PLAIN };

#[derive(Debug, PartialEq)]
struct Ignorable(Outcome<String>);

impl std::ops::Deref for Ignorable {
    type Target = Outcome<String>;
    fn deref(&self) -> &Outcome<String> {
        &self.0
    }
}

struct T {
    files: Files,
    tree: Tree<String>,
    now: f64,
    dir: LayoutDirection,
    installs: usize,
}

impl T {
    fn new(spec: &str, tree: Tree<String>) -> T {
        let Parsed { files, expanded } = parse(spec);
        T {
            files,
            tree: tree.with_expanded(expanded),
            now: 10.0,
            dir: LayoutDirection::LeftToRight,
            installs: 0,
        }
    }

    fn single() -> T {
        T::new(SIDEBAR, Tree::single(false))
    }

    fn multiple() -> T {
        T::new(SIDEBAR, Tree::multiple())
    }

    fn km(&mut self, key: KeyName<'_>, mods: Mods) -> Ignorable {
        self.now += 0.1;
        let press = KeyPress {
            key,
            mods,
            repeat: false,
            now: self.now,
        };
        Ignorable(self.tree.on_key(&self.files, &press, self.dir))
    }

    fn k(&mut self, key: KeyName<'_>) -> Ignorable {
        self.km(key, PLAIN)
    }

    fn repeat(&mut self, key: KeyName<'_>, mods: Mods) -> Ignorable {
        let press = KeyPress {
            key,
            mods,
            repeat: true,
            now: self.now,
        };
        Ignorable(self.tree.on_key(&self.files, &press, self.dir))
    }

    fn apply(&mut self, input: Input<String>) -> Ignorable {
        Ignorable(self.tree.apply(&self.files, input))
    }

    fn reveal(&mut self, key: &str) {
        let out = self.apply(Input::Reveal(key.into()));
        assert!(out.handled, "reveal {key}");
        assert_eq!(self.active(), key);
    }

    fn press(&mut self, key: &str, by: PressedBy) -> Ignorable {
        self.apply(Input::Press {
            key: key.into(),
            by,
        })
    }

    fn click(&mut self, key: &str, mods: Mods) -> Ignorable {
        self.press(key, PressedBy::Pointer(mods))
    }

    fn active(&self) -> String {
        let rows = self.tree.rows(&self.files);
        rows.active()
            .and_then(|i| rows.get(i))
            .map_or(String::new(), |r| r.key().clone())
    }

    fn shown(&self) -> Vec<String> {
        shown(&self.tree.rows(&self.files))
    }

    fn selected(&self) -> Vec<String> {
        self.tree.selected(&self.files)
    }

    fn finish(&mut self, id: LoadId, children: Option<&[&str]>) -> Result<Ignorable, Refused> {
        let load = self.tree.accepts(&self.files, id)?;
        let result = match children {
            Some(children) => {
                self.installs += 1;
                self.files.list(load.key(), children);
                Loaded::Ok
            }
            None => Loaded::Failed,
        };
        Ok(self.apply(Input::Finish { load, result }))
    }
}

fn keys(out: &Outcome<String>) -> Vec<String> {
    out.loads.iter().map(|l| l.key.clone()).collect()
}

fn only_load(out: &Outcome<String>) -> LoadRequest<String> {
    assert_eq!(out.loads.len(), 1, "one load: {:?}", out.loads);
    out.loads[0].clone()
}

#[test]
fn up_and_down_move_over_visible_rows_clamped_disabled_included() {
    let mut t = T::single();
    for expect in ["Apple", "Banana", "Bitter melon", "Vegetables"] {
        assert!(t.k(Down).handled);
        assert_eq!(t.active(), expect);
    }
    t.reveal("Fruits");
    assert!(t.k(Up).handled, "Up at the first row is still the tree's");
    assert_eq!(t.active(), "Fruits", "clamped, no wrap");
    assert!(t.k(End).handled);
    assert_eq!(t.active(), "Zucchini", "End: the last visible row");
    assert!(t.k(Down).handled);
    assert_eq!(t.active(), "Zucchini");
    t.k(Up);
    assert_eq!(t.active(), "Empty");
    t.k(Home);
    assert_eq!(t.active(), "Fruits");
}

#[test]
fn right_expands_then_enters_and_passes_on_a_leaf() {
    let mut t = T::single();
    t.reveal("Roots");
    let out = t.k(Right);
    assert!(out.handled);
    assert_eq!(t.active(), "Roots", "expanding moves nothing");
    assert!(
        t.shown().contains(&"      Beet".to_owned()) || t.shown().contains(&"    Beet".to_owned())
    );
    t.k(Right);
    assert_eq!(
        t.active(),
        "Beet",
        "Right on an expanded branch enters its first child"
    );
    assert!(!t.k(Right).handled, "Right on a leaf passes");
    t.reveal("Empty");
    assert!(t.k(Right).handled, "an open empty branch keeps Right");
    assert_eq!(t.active(), "Empty");
}

#[test]
fn left_collapses_then_goes_to_the_parent_and_passes_at_the_top() {
    let mut t = T::single();
    t.reveal("Kale");
    t.k(Left);
    assert_eq!(t.active(), "Leafy", "Left on a leaf goes to the parent");
    t.k(Left);
    assert!(
        t.shown().contains(&"  -Leafy <".to_owned()),
        "{:?}",
        t.shown()
    );
    t.k(Left);
    assert_eq!(t.active(), "Vegetables");
    t.k(Left);
    assert!(t.shown().contains(&"-Vegetables <".to_owned()));
    assert!(!t.k(Left).handled, "Left at the top level passes");
}

#[test]
fn right_and_left_swap_right_to_left() {
    let mut t = T::single();
    t.dir = LayoutDirection::RightToLeft;
    t.reveal("Roots");
    assert!(t.k(Right).handled);
    assert_eq!(
        t.active(),
        "Vegetables",
        "right to left, Right goes out to the parent"
    );
    t.reveal("Roots");
    t.k(Left);
    t.k(Left);
    assert_eq!(
        t.active(),
        "Beet",
        "right to left, Left expands then enters"
    );
    t.reveal("Leafy");
    t.km(Right, ALT);
    assert!(
        t.shown().contains(&"  -Leafy <".to_owned()),
        "Alt follows the swap"
    );
    t.km(Left, ALT);
    assert!(t.shown().contains(&"  +Leafy <".to_owned()));
}

#[test]
fn alt_right_expands_every_loaded_enabled_branch_below_and_loads_the_unloaded() {
    let spec = "
Root
  A
    A1
  !Shut
    S1
  Lazy?
  Leaf
";
    let mut t = T::new(spec, Tree::single(false));
    let out = t.km(Right, ALT);
    assert!(out.handled);
    assert_eq!(
        t.shown(),
        ["+Root <", "  +A", "    A1", "  -!Shut", "  ~Lazy", "  Leaf"],
        "a disabled branch stays closed; an unloaded one loads"
    );
    assert_eq!(keys(&out), ["Lazy"]);
    assert!(
        !out.announce.contains(&Announce::Loading("Lazy".into())),
        "a load deep intent seeds says nothing"
    );
    assert!(t.km(Right, ALT).loads.is_empty(), "again: no second load");
}

#[test]
fn alt_left_collapses_deeply_even_from_a_collapsed_branch_and_on_a_leaf_goes_up() {
    let mut t = T::single();
    t.reveal("Vegetables");
    t.k(Left);
    assert!(t.shown().contains(&"-Vegetables <".to_owned()));
    t.km(Left, ALT);
    t.k(Right);
    assert!(
        t.shown().contains(&"  -Leafy".to_owned()),
        "Alt+Left on a collapsed branch closed Leafy too: {:?}",
        t.shown()
    );
    t.reveal("Apple");
    t.km(Left, ALT);
    assert_eq!(
        t.active(),
        "Fruits",
        "Alt+Left on a leaf goes to the parent"
    );
}

#[test]
fn star_expands_loaded_enabled_siblings_moves_nothing_and_is_consumed_with_shift_primary_or_alt() {
    let spec = "
A
  A1
B
  B1
!C
  C1
Lazy?
D
";
    let mut t = T::new(spec, Tree::single(false));
    t.k(Down);
    let out = t.k(Text("*"));
    assert!(out.handled);
    assert!(out.loads.is_empty(), "an unloaded sibling isn't loaded");
    assert_eq!(t.active(), "B", "focus stays");
    assert_eq!(
        t.shown(),
        ["+A", "  A1", "+B <", "  B1", "-!C", "-Lazy", "D"]
    );
    for mods in [PRIMARY, ALT, SHIFT] {
        assert!(t.km(Text("*"), mods).handled, "consumed with {mods:?}");
    }
    assert!(t.km(Shortcut('*'), PRIMARY).handled);
    t.reveal("D");
    assert!(t.k(Text("*")).handled, "consumed with nothing to expand");
    let out = t.k(Text("a"));
    assert_eq!(t.active(), "A", "the next letter starts a fresh query");
    assert!(out.handled);
}

#[test]
fn typeahead_runs_over_visible_rows_only_disabled_included() {
    let mut t = T::single();
    t.k(Text("b"));
    assert_eq!(t.active(), "Banana");
    t.k(Text("b"));
    assert_eq!(
        t.active(),
        "Bitter melon",
        "a repeated letter cycles onto a disabled row"
    );
    t.now += 2.0;
    let out = t.k(Text("be"));
    assert!(!out.handled, "Beet is hidden under Roots: no match passes");
    assert_eq!(t.active(), "Bitter melon");
    t.now += 2.0;
    t.k(Text("l"));
    t.k(Text("o"));
    assert_eq!(t.active(), "Locked", "lo: the disabled branch");
    t.now += 2.0;
    for c in ["b", "i", "t", "t", "e", "r"] {
        t.k(Text(c));
    }
    assert!(
        t.k(Space).handled,
        "Space during a live query types a space"
    );
    assert_eq!(t.selected(), Vec::<String>::new(), "and selects nothing");
    t.k(Text("m"));
    assert_eq!(t.active(), "Bitter melon");
}

#[test]
fn page_keys_escape_and_unused_modified_keys_pass_through() {
    let mut t = T::single();
    t.k(Down);
    for (key, mods) in [
        (PageDown, PLAIN),
        (PageUp, PLAIN),
        (Escape, PLAIN),
        (Up, PRIMARY),
        (Down, ALT),
        (Right, PRIMARY),
        (Left, PRIMARY),
        (Enter, PRIMARY),
        (Shortcut('a'), PRIMARY),
    ] {
        let out = t.km(key, mods);
        assert!(!out.handled, "{key:?} {mods:?} passes");
        assert_eq!(t.active(), "Apple");
    }
}

#[test]
fn repeats_of_enter_space_and_select_all_are_consumed_and_do_nothing() {
    let mut t = T::multiple();
    t.k(Down);
    for (key, mods) in [(Enter, PLAIN), (Space, PLAIN), (Shortcut('a'), PRIMARY)] {
        let out = t.repeat(key, mods);
        assert!(out.handled, "{key:?} repeat is consumed");
        assert!(!out.changes.selection && out.action.is_none());
    }
    assert_eq!(t.selected(), Vec::<String>::new());
}

#[test]
fn tab_passes_and_forgets_the_active_row() {
    let mut t = T::single();
    t.k(Down);
    t.k(Down);
    let out = t.k(Tab);
    assert!(!out.handled);
    assert!(out.changes.active);
    assert_eq!(
        t.active(),
        "Fruits",
        "re-entry: the first row, nothing being selected"
    );
}

#[test]
fn no_key_selects_expands_or_activates_a_disabled_row() {
    for mut t in [
        T::single(),
        T::multiple(),
        T::new(SIDEBAR, Tree::single(true)),
    ] {
        t.reveal("Bitter melon");
        let before = t.selected();
        let space = t.k(Space);
        assert!(space.handled, "Space on a disabled row is still the tree's");
        let enter = t.k(Enter);
        assert!(
            enter.handled && enter.action.is_none(),
            "Enter runs no action"
        );
        assert_eq!(t.active(), "Bitter melon");
        assert_eq!(t.selected(), before);
        t.reveal("Locked");
        assert!(
            !t.k(Right).handled,
            "Right passes on a closed disabled branch"
        );
        assert!(
            t.km(Right, ALT).handled,
            "Alt+Right is consumed and opens nothing"
        );
        assert!(t.k(Text("*")).loads.is_empty());
        assert!(t.k(Enter).action.is_none());
        assert!(
            t.shown().contains(&"-!Locked <".to_owned()),
            "{:?}",
            t.shown()
        );
    }
}

#[test]
fn an_expanded_disabled_branch_enters_on_right_and_never_collapses() {
    let mut t = T::new(
        SIDEBAR,
        Tree::single(false).with_expanded(["Locked".into()]),
    );
    t.reveal("Locked");
    assert!(t.shown().contains(&"+!Locked <".to_owned()));
    t.k(Right);
    assert_eq!(t.active(), "Key");
    t.k(Left);
    assert_eq!(t.active(), "Locked");
    assert!(!t.k(Left).handled, "it can't collapse, and it is top level");
    t.km(Left, ALT);
    t.apply(Input::Collapse("Locked".into()));
    t.apply(Input::Disclose {
        key: "Locked".into(),
        deep: false,
    });
    assert!(
        t.shown().contains(&"+!Locked <".to_owned()),
        "no input closes it"
    );
}

#[test]
fn a_pointer_press_on_a_disabled_row_makes_it_active_and_focuses_and_nothing_else() {
    let mut t = T::multiple();
    let out = t.click("Bitter melon", PLAIN);
    assert!(out.handled && out.focus);
    assert_eq!(out.action, None);
    assert_eq!(t.active(), "Bitter melon");
    assert_eq!(t.selected(), Vec::<String>::new());
    let out = t.click("Locked", SHIFT);
    assert!(out.focus && !out.changes.expanded && !out.changes.selection);
}

#[test]
fn assistive_technology_and_the_app_refuse_a_disabled_row() {
    let mut t = T::single();
    let out = t.press("Locked", PressedBy::Assistive);
    assert!(
        !out.handled,
        "a queued assistive press on a disabled row is refused"
    );
    let out = t.press("Bitter melon", PressedBy::Assistive);
    assert!(!out.handled && out.action.is_none());
    assert!(!t.apply(Input::Expand("Locked".into())).changes.expanded);
    let out = t.apply(Input::Disclose {
        key: "Locked".into(),
        deep: true,
    });
    assert!(
        out.focus && !out.changes.expanded,
        "the indicator focuses only"
    );
    let mut lazy = T::single();
    lazy.files.disable("Remote", true);
    assert!(
        lazy.apply(Input::Expand("Remote".into())).loads.is_empty(),
        "no load either"
    );
    assert!(lazy.shown().contains(&"-!Remote".to_owned()));
}

#[test]
fn reveal_refuses_a_closed_disabled_ancestor_without_partial_expansion_and_passes_an_open_one() {
    let mut t = T::new(SIDEBAR, Tree::single(false).with_expanded([]));
    t.tree = Tree::single(false);
    let before = t.shown();
    assert!(!t.apply(Input::Reveal("Key".into())).handled);
    assert_eq!(t.shown(), before, "nothing opened");
    let mut t = T::new(
        SIDEBAR,
        Tree::single(false).with_expanded(["Locked".into()]),
    );
    let out = t.apply(Input::Reveal("Key".into()));
    assert!(out.handled && out.focus);
    assert_eq!(
        t.active(),
        "Key",
        "an open disabled ancestor passes, and a disabled row focuses"
    );
}

#[test]
fn none_mode_passes_space_and_enter_presses_without_selecting() {
    let mut t = T::new(SIDEBAR, Tree::none());
    assert!(!t.k(Space).handled, "Space passes in none mode");
    let out = t.k(Enter);
    assert_eq!(out.action.as_deref(), Some("Fruits"));
    assert!(
        t.shown()[0].starts_with("-Fruits"),
        "Enter toggled the branch"
    );
    t.click("Zucchini", PLAIN);
    assert!(
        t.shown().iter().all(|r| !r.contains('*')),
        "{:?}",
        t.shown()
    );
    assert!(!t.tree.selects());
}

#[test]
fn single_manual_moves_without_selecting_and_automatic_selects_enabled_rows() {
    let mut manual = T::single();
    manual.k(Down);
    manual.k(End);
    assert_eq!(manual.selected(), Vec::<String>::new());
    let mut auto = T::new(SIDEBAR, Tree::single(true));
    auto.k(Down);
    assert_eq!(auto.selected(), ["Apple"]);
    auto.k(Down);
    auto.k(Down);
    assert_eq!(auto.active(), "Bitter melon");
    assert_eq!(
        auto.selected(),
        ["Banana"],
        "landing on a disabled row selects nothing"
    );
    auto.k(Text("z"));
    assert_eq!(auto.selected(), ["Zucchini"], "typeahead moves select too");
    auto.k(Left);
    assert_eq!(auto.selected(), ["Zucchini"]);
}

#[test]
fn single_automatic_moves_without_selecting_while_shift_is_held() {
    let mut t = T::new(SIDEBAR, Tree::single(true));
    for key in [Down, End, Up, Home] {
        let out = t.km(key, SHIFT);
        assert!(out.handled && !out.changes.selection, "Shift+{key:?}");
    }
    t.km(Down, SHIFT);
    assert_eq!(t.active(), "Apple");
    assert!(
        t.selected().is_empty(),
        "vercel follows focus only without Shift"
    );
    t.k(Down);
    assert_eq!(t.selected(), ["Banana"], "a plain move still selects");
}

#[test]
fn single_space_selects_then_deselects_and_enter_selects_toggles_and_acts() {
    let mut t = T::single();
    t.k(Down);
    t.k(Space);
    assert_eq!(t.selected(), ["Apple"]);
    t.k(Space);
    assert_eq!(
        t.selected(),
        Vec::<String>::new(),
        "vercel's toggle deselects"
    );
    t.km(Space, PRIMARY);
    assert_eq!(t.selected(), ["Apple"], "Ctrl or ⌘+Space toggles too");
    t.reveal("Vegetables");
    let out = t.k(Enter);
    assert_eq!(t.selected(), ["Vegetables"]);
    assert!(
        t.shown().contains(&"-Vegetables* <".to_owned()),
        "{:?}",
        t.shown()
    );
    assert_eq!(out.action.as_deref(), Some("Vegetables"));
    let out = t.km(Down, SHIFT);
    assert_eq!(t.active(), "Locked");
    assert!(
        !out.changes.selection,
        "Shift moves without extending in single mode"
    );
}

#[test]
fn multiple_space_toggles_and_shift_extends_from_the_anchor_keeping_the_rest() {
    let mut t = T::multiple();
    t.k(Space);
    t.k(Down);
    t.k(Down);
    t.k(Space);
    assert_eq!(t.selected(), ["Fruits", "Banana"]);
    t.km(Down, SHIFT);
    t.km(Down, SHIFT);
    assert_eq!(
        t.selected(),
        ["Fruits", "Banana", "Vegetables"],
        "the range from the anchor Banana, past disabled Bitter melon, added to the rest"
    );
    t.km(Up, SHIFT);
    t.km(Up, SHIFT);
    assert_eq!(
        t.selected(),
        ["Fruits", "Banana"],
        "it shrinks back to its baseline"
    );
    t.km(Up, SHIFT);
    assert_eq!(t.selected(), ["Fruits", "Apple", "Banana"]);
    t.reveal("Zucchini");
    t.km(Space, SHIFT);
    assert!(
        t.selected().contains(&"Zucchini".to_owned()),
        "Shift+Space extends to here"
    );
    assert!(
        !t.selected().contains(&"Locked".to_owned()),
        "never a disabled row"
    );
}

#[test]
fn multiple_shift_home_and_end_extend_with_or_without_primary() {
    for mods in [
        SHIFT,
        Mods {
            primary: true,
            ..SHIFT
        },
    ] {
        let mut t = T::multiple();
        t.reveal("Kale");
        t.k(Space);
        t.km(End, mods);
        assert_eq!(
            t.selected(),
            ["Kale", "Chard", "Roots", "Remote", "Empty", "Zucchini"],
            "{mods:?}"
        );
        t.km(Home, mods);
        assert_eq!(
            t.selected(),
            ["Fruits", "Apple", "Banana", "Vegetables", "Leafy", "Kale"],
            "{mods:?}"
        );
    }
}

#[test]
fn multiple_primary_a_selects_all_visible_then_none_dropping_hidden_rows() {
    let mut t = T::multiple();
    t.reveal("Kale");
    t.k(Space);
    t.reveal("Vegetables");
    t.k(Left);
    let out = t.km(Shortcut('a'), PRIMARY);
    assert!(out.handled);
    assert_eq!(
        t.selected(),
        [
            "Fruits",
            "Apple",
            "Banana",
            "Vegetables",
            "Remote",
            "Empty",
            "Zucchini"
        ],
        "every visible enabled row; hidden Kale drops out"
    );
    assert!(out.announce.contains(&Announce::SelectedCount(7)));
    t.km(Shortcut('a'), PRIMARY);
    assert_eq!(
        t.selected(),
        Vec::<String>::new(),
        "all were selected: none"
    );
}

#[test]
fn multiple_announces_the_count_hidden_rows_included_and_a_collapse_keeps_them() {
    let mut t = T::multiple();
    t.reveal("Kale");
    t.k(Space);
    t.k(Down);
    let out = t.k(Space);
    assert_eq!(out.announce, [Announce::SelectedCount(2)]);
    t.reveal("Vegetables");
    t.k(Left);
    assert_eq!(
        t.selected(),
        ["Kale", "Chard"],
        "collapsing keeps hidden rows selected"
    );
    t.k(Down);
    t.k(Down);
    let out = t.k(Space);
    assert_eq!(
        out.announce,
        [Announce::SelectedCount(3)],
        "hidden rows count"
    );
}

#[test]
fn a_plain_press_chooses_in_single_and_toggles_in_multiple() {
    let mut single = T::single();
    single.click("Apple", PLAIN);
    single.click("Banana", PLAIN);
    assert_eq!(single.selected(), ["Banana"]);
    let out = single.click("Banana", PRIMARY);
    assert!(out.changes.selection);
    assert_eq!(
        single.selected(),
        Vec::<String>::new(),
        "⌘ deselects in single mode"
    );
    let mut multi = T::multiple();
    multi.click("Apple", PLAIN);
    multi.click("Banana", PLAIN);
    assert_eq!(multi.selected(), ["Apple", "Banana"]);
    multi.click("Apple", PLAIN);
    assert_eq!(multi.selected(), ["Banana"]);
    multi.click("Chard", SHIFT);
    assert_eq!(
        multi.selected(),
        ["Apple", "Banana", "Vegetables", "Leafy", "Kale", "Chard"],
        "Shift extends from the anchor (the last toggled row), adding to the rest and \
         skipping disabled rows"
    );
}

#[test]
fn a_press_selects_then_toggles_a_branch_only_with_expand_on_press_then_acts() {
    let mut on = T::single();
    let out = on.click("Roots", PLAIN);
    assert!(out.focus);
    assert_eq!(out.action.as_deref(), Some("Roots"));
    assert!(
        on.shown().contains(&"  +Roots* <".to_owned()),
        "{:?}",
        on.shown()
    );
    let mut off = T::new(SIDEBAR, Tree::single(false).with_expand_on_press(false));
    off.click("Roots", PLAIN);
    off.k(Enter);
    assert!(
        off.shown().contains(&"  -Roots* <".to_owned()),
        "{:?}",
        off.shown()
    );
}

#[test]
fn an_assistive_press_toggles_a_branch_only_and_selects_and_acts_on_a_leaf() {
    let mut t = T::new(SIDEBAR, Tree::single(false).with_expand_on_press(false));
    let out = t.press("Roots", PressedBy::Assistive);
    assert!(out.handled && !out.focus && out.action.is_none());
    assert_eq!(t.selected(), Vec::<String>::new());
    assert!(
        t.shown().contains(&"  +Roots <".to_owned()),
        "expand-on-press off or not"
    );
    t.press("Roots", PressedBy::Assistive);
    assert!(t.shown().contains(&"  -Roots <".to_owned()));
    let out = t.press("Apple", PressedBy::Assistive);
    assert_eq!(out.action.as_deref(), Some("Apple"));
    assert_eq!(t.selected(), ["Apple"]);
}

#[test]
fn the_indicator_toggles_without_selecting_and_alt_goes_deep() {
    let mut t = T::single();
    let out = t.apply(Input::Disclose {
        key: "Vegetables".into(),
        deep: false,
    });
    assert!(out.focus && out.action.is_none() && !out.changes.selection);
    assert!(t.shown().contains(&"-Vegetables <".to_owned()));
    t.apply(Input::Disclose {
        key: "Vegetables".into(),
        deep: true,
    });
    assert!(
        t.shown().contains(&"  +Roots".to_owned()),
        "{:?}",
        t.shown()
    );
    assert_eq!(t.selected(), Vec::<String>::new());
}

#[test]
fn a_press_on_a_row_that_no_longer_shows_is_unhandled() {
    let mut t = T::single();
    assert!(!t.click("Beet", PLAIN).handled);
    assert!(!t.press("Gone", PressedBy::Assistive).handled);
}

#[test]
fn collapsing_around_the_active_row_moves_it_to_the_collapsed_ancestor_by_every_path() {
    type Collapse = fn(&mut T);
    let paths: [(&str, Collapse); 7] = [
        ("the indicator, deeply", |t| {
            t.apply(Input::Disclose {
                key: "Vegetables".into(),
                deep: true,
            });
        }),
        ("the indicator", |t| {
            t.apply(Input::Disclose {
                key: "Vegetables".into(),
                deep: false,
            });
        }),
        ("a pointer press", |t| {
            t.click("Vegetables", PLAIN);
        }),
        ("assistive technology", |t| {
            t.press("Vegetables", PressedBy::Assistive);
        }),
        ("the app", |t| {
            t.apply(Input::Collapse("Vegetables".into()));
        }),
        ("the app's data unloading it", |t| t.files.unload("Leafy")),
        ("the app's data making it a leaf", |t| {
            t.files.nodes.get_mut("Leafy").unwrap().kind = ui_behaviors::tree::Kind::Leaf
        }),
    ];
    for (name, collapse) in paths {
        let mut t = T::single();
        t.reveal("Kale");
        collapse(&mut t);
        let expect = if name.starts_with("the app's data") {
            "Leafy"
        } else {
            "Vegetables"
        };
        assert_eq!(t.active(), expect, "{name}");
    }
}

#[test]
fn recovery_goes_to_the_outermost_collapsed_ancestor_and_reopening_keeps_it() {
    use ui_behaviors::tree::Kind;
    let mut t = T::single();
    t.reveal("Kale");
    t.files.nodes.get_mut("Leafy").unwrap().kind = Kind::Unloaded;
    t.files.nodes.get_mut("Vegetables").unwrap().kind = Kind::Unloaded;
    assert_eq!(t.active(), "Vegetables", "outermost, not Leafy");
    assert!(t.tree.settle(&t.files));
    t.files.nodes.get_mut("Leafy").unwrap().kind = Kind::Branch;
    t.files.nodes.get_mut("Vegetables").unwrap().kind = Kind::Branch;
    assert_eq!(
        t.active(),
        "Vegetables",
        "settled, so showing Kale again doesn't pull it back"
    );
    t.reveal("Kale");
    t.apply(Input::Collapse("Vegetables".into()));
    t.apply(Input::Expand("Vegetables".into()));
    assert_eq!(
        t.active(),
        "Vegetables",
        "a reopened branch doesn't pull focus back"
    );
}

#[test]
fn settle_persists_a_hide_by_the_apps_data_in_depth_calls() {
    let mut t = T::single();
    t.reveal("Kale");
    t.files.nodes.get_mut("Leafy").unwrap().kind = ui_behaviors::tree::Kind::Unloaded;
    t.files.calls.reset();
    assert!(t.tree.settle(&t.files));
    let reads = t.files.calls.parent.get() + t.files.calls.kind.get();
    assert!(
        reads <= 2 * 3,
        "O(depth): {reads} reads for a row three levels down"
    );
    assert_eq!(t.files.calls.children.get(), 0, "no walk");
    t.files.nodes.get_mut("Leafy").unwrap().kind = ui_behaviors::tree::Kind::Branch;
    assert_eq!(
        t.active(),
        "Leafy",
        "showing it again doesn't pull focus back"
    );
    assert!(!t.tree.settle(&t.files), "idempotent");
}

#[test]
fn removing_the_active_row_moves_it_to_its_nearest_remaining_ancestor() {
    let mut t = T::single();
    t.reveal("Kale");
    t.files.remove("Kale");
    assert_eq!(t.active(), "Leafy");
    t.reveal("Chard");
    t.files.remove("Leafy");
    assert_eq!(t.active(), "Vegetables", "both the row and its parent went");
}

#[test]
fn removing_every_ancestor_falls_back_to_the_first_visible_row_not_the_first_selected() {
    let mut t = T::single();
    t.click("Zucchini", PLAIN);
    t.reveal("Kale");
    t.files.remove("Vegetables");
    assert_eq!(t.active(), "Fruits");
}

#[test]
fn moving_the_active_row_to_the_top_level_keeps_it_active() {
    let mut t = T::new("Parent+\n  Child\nOther\n", Tree::single(false));
    t.reveal("Child");
    t.files.nodes.get_mut("Parent").unwrap().children.clear();
    t.files.nodes.get_mut("Child").unwrap().parent = None;
    t.files.roots.push("Child".into());
    assert_eq!(ui_behaviors::tree::audit(&t.files), Ok(()));
    assert_eq!(t.active(), "Child", "a top-level row is not a removed one");
    t.tree.settle(&t.files);
    assert_eq!(t.active(), "Child", "and settling keeps it");
}

#[test]
fn a_move_by_the_app_refreshes_where_the_active_row_sits() {
    let mut t = T::new("Old+\n  Child\nNew+\n  Sibling\n", Tree::single(false));
    t.reveal("Child");
    t.files.nodes.get_mut("Old").unwrap().children.clear();
    t.files.nodes.get_mut("Child").unwrap().parent = Some("New".into());
    t.files
        .nodes
        .get_mut("New")
        .unwrap()
        .children
        .push("Child".into());
    assert_eq!(ui_behaviors::tree::audit(&t.files), Ok(()));
    t.tree.settle(&t.files);
    assert_eq!(t.active(), "Child");
    t.files.remove("Child");
    assert_eq!(
        t.active(),
        "New",
        "the nearest ancestor of where it sat at the last settle"
    );
}

#[test]
fn recovery_from_a_removed_top_level_row_is_stored() {
    let mut t = T::new("First\nTarget\nLast\n", Tree::single(false));
    t.reveal("Target");
    let node = t.files.nodes["Target"].clone();
    t.files.remove("Target");
    assert!(t.tree.settle(&t.files), "the first row is stored");
    assert!(!t.tree.settle(&t.files), "idempotent");
    t.files.nodes.insert("Target".into(), node);
    t.files.roots.insert(1, "Target".into());
    assert_eq!(
        t.active(),
        "First",
        "restoring Target doesn't pull focus back"
    );
}

#[test]
fn removing_a_ten_thousand_deep_outline_recovers_without_recursion() {
    use std::borrow::Cow;
    use ui_behaviors::tree::{Kind, Outline};

    const DEEPEST: usize = 9_998;
    struct Chain {
        present: bool,
        children: Vec<[usize; 1]>,
    }
    impl Outline for Chain {
        type Key = usize;
        fn children(&self, key: Option<&usize>) -> &[usize] {
            match key {
                None if self.present => &[0, DEEPEST + 1],
                None => &[DEEPEST + 1],
                Some(k) if self.present && *k < DEEPEST => &self.children[*k],
                _ => &[],
            }
        }
        fn parent(&self, key: &usize) -> Option<usize> {
            (self.present && *key > 0 && *key <= DEEPEST).then(|| key - 1)
        }
        fn label(&self, key: &usize) -> Cow<'_, str> {
            Cow::Owned(key.to_string())
        }
        fn kind(&self, key: &usize) -> Kind {
            if self.present && *key < DEEPEST {
                Kind::Branch
            } else {
                Kind::Leaf
            }
        }
    }
    let mut outline = Chain {
        present: true,
        children: (1..=DEEPEST).map(|i| [i]).collect(),
    };
    assert_eq!(ui_behaviors::tree::audit(&outline), Ok(()));
    let mut tree = Tree::none().with_expanded(0..DEEPEST);
    let _ = tree.apply(&outline, Input::Reveal(DEEPEST));
    assert_eq!(tree.rows(&outline).len(), DEEPEST + 2);
    outline.present = false;
    assert_eq!(ui_behaviors::tree::audit(&outline), Ok(()));
    assert!(tree.settle(&outline), "every remembered ancestor is gone");
    let rows = tree.rows(&outline);
    assert_eq!(
        rows.get(rows.active().unwrap()).unwrap().key(),
        &(DEEPEST + 1),
        "the first row"
    );
}

#[test]
fn entry_stores_the_row_it_enters_on_so_a_hide_right_after_recovers_it() {
    type Hide = fn(&mut T);
    let hides: [(&str, Hide, &str); 2] = [
        (
            "the app collapses Vegetables",
            |t| {
                t.apply(Input::Collapse("Vegetables".into()));
            },
            "Vegetables",
        ),
        (
            "the app's data makes Leafy a leaf",
            |t| t.files.nodes.get_mut("Leafy").unwrap().kind = ui_behaviors::tree::Kind::Leaf,
            "Leafy",
        ),
    ];
    for (name, hide, expect) in hides {
        let mut t = T::single();
        t.click("Kale", PLAIN);
        t.tree.focus_left();
        assert!(t.tree.settle(&t.files), "{name}: entry stores a row");
        assert!(!t.tree.settle(&t.files), "{name}: idempotent");
        assert_eq!(t.active(), "Kale", "{name}: the selected row");
        hide(&mut t);
        assert_eq!(t.active(), expect, "{name}: the row that shows it now");
    }
}

#[test]
fn reentry_is_the_first_selected_visible_row_else_the_first_row_in_every_mode() {
    for tree in [
        Tree::none(),
        Tree::single(false),
        Tree::single(true),
        Tree::multiple(),
    ] {
        let mut t = T::new(SIDEBAR, tree);
        let selects = t.tree.selects();
        t.click("Chard", PLAIN);
        t.click("Kale", PRIMARY);
        t.reveal("Zucchini");
        assert!(t.tree.focus_left());
        let entry = if selects { "Kale" } else { "Fruits" };
        assert_eq!(t.active(), entry, "the first selected row, in row order");
        assert!(!t.tree.focus_left(), "idempotent");
        t.apply(Input::Collapse("Leafy".into()));
        assert_eq!(t.active(), "Fruits", "a hidden selected row isn't entered");
    }
}

#[test]
fn focus_left_and_tick_read_no_outline() {
    let mut t = T::multiple();
    t.k(Down);
    t.files.calls.reset();
    assert!(t.tree.focus_left());
    t.tree.tick(100.0);
    assert_eq!(t.files.calls.total(), 0);
}

#[test]
fn reveal_expands_ancestors_activates_focuses_and_reveals_and_converges() {
    let mut t = T::new(SIDEBAR, Tree::single(false));
    t.tree = Tree::single(false);
    let out = t.apply(Input::Reveal("Kale".into()));
    assert!(out.handled && out.focus);
    assert_eq!(out.reveal.as_deref(), Some("Kale"));
    assert_eq!(t.active(), "Kale");
    assert!(t.shown().contains(&"+Vegetables".to_owned()));
    let again = t.apply(Input::Reveal("Kale".into()));
    assert!(again.handled && !again.changes.expanded && !again.changes.active);
    assert!(!t.apply(Input::Reveal("Nowhere".into())).handled);
}

#[test]
fn an_expand_requests_one_load_announces_loading_and_never_a_second() {
    let mut t = T::single();
    t.reveal("Remote");
    let out = t.k(Right);
    assert_eq!(keys(&out), ["Remote"]);
    assert_eq!(out.announce, [Announce::Loading("Remote".into())]);
    let rows = t.tree.rows(&t.files);
    let row = rows.get(rows.index_of(&"Remote".into()).unwrap()).unwrap();
    assert!(row.disclosure().busy());
    assert_eq!(row.disclosure().expanded(), Some(false));
    for out in [
        t.k(Right),
        t.k(Enter),
        t.click("Remote", PLAIN),
        t.press("Remote", PressedBy::Assistive),
        t.apply(Input::Expand("Remote".into())),
        t.apply(Input::Disclose {
            key: "Remote".into(),
            deep: true,
        }),
    ] {
        assert!(out.loads.is_empty(), "no second load");
    }
}

#[test]
fn a_successful_load_installs_once_and_expands_the_branch() {
    let mut t = T::single();
    t.reveal("Remote");
    let load = only_load(&t.k(Right));
    let out = t.finish(load.id, Some(&["Doc 1", "Doc 2"])).unwrap();
    assert_eq!(t.installs, 1);
    assert!(out.changes.expanded);
    assert_eq!(out.announce, [Announce::Expanded("Remote".into())]);
    assert!(t.shown().contains(&"+Remote <".to_owned()));
    assert_eq!(
        t.finish(load.id, Some(&["Doc 1"])),
        Err(Refused::Stale),
        "a duplicate"
    );
    assert_eq!(t.installs, 1, "is never installed");
}

#[test]
fn a_failed_load_announces_ends_busy_and_the_next_expand_retries_with_a_new_id() {
    let mut t = T::single();
    t.reveal("Remote");
    let first = only_load(&t.k(Right));
    let out = t.finish(first.id, None).unwrap();
    assert_eq!(out.announce, [Announce::LoadFailed("Remote".into())]);
    assert!(
        t.shown().contains(&"xRemote <".to_owned()),
        "{:?}",
        t.shown()
    );
    let retry = only_load(&t.k(Right));
    assert_ne!(retry.id, first.id);
    assert_eq!(t.finish(first.id, None), Err(Refused::Stale));
    t.finish(retry.id, Some(&["Doc"])).unwrap();
    assert!(t.shown().contains(&"+Remote <".to_owned()));
}

#[test]
fn an_explicit_collapse_revokes_the_load_and_the_next_expand_mints_a_new_one() {
    let mut t = T::single();
    let first = only_load(&t.apply(Input::Expand("Remote".into())));
    t.apply(Input::Collapse("Remote".into()));
    assert!(t.shown().contains(&"-Remote".to_owned()), "no longer busy");
    assert_eq!(t.finish(first.id, Some(&["Doc"])), Err(Refused::Stale));
    assert_eq!(t.installs, 0);
    let second = only_load(&t.apply(Input::Expand("Remote".into())));
    assert_ne!(second.id, first.id);
}

#[test]
fn a_removed_or_disabled_branch_refuses_its_result_and_stops_loading() {
    let mut t = T::single();
    let load = only_load(&t.apply(Input::Expand("Remote".into())));
    t.files.disable("Remote", true);
    assert_eq!(t.finish(load.id, Some(&["Doc"])), Err(Refused::Revoked));
    assert_eq!(t.installs, 0);
    t.files.disable("Remote", false);
    assert!(t.shown().contains(&"-Remote".to_owned()), "not stuck busy");
    let load = only_load(&t.apply(Input::Expand("Remote".into())));
    t.files.remove("Remote");
    assert_eq!(t.finish(load.id, Some(&["Doc"])), Err(Refused::Revoked));
    assert_eq!(t.installs, 0);
}

#[test]
fn an_ok_that_lists_nothing_fails() {
    let mut t = T::single();
    let load = only_load(&t.apply(Input::Expand("Remote".into())));
    let accepted = t.tree.accepts(&t.files, load.id).unwrap();
    let out = t.apply(Input::Finish {
        load: accepted,
        result: Loaded::Ok,
    });
    assert_eq!(out.announce, [Announce::LoadFailed("Remote".into())]);
}

#[test]
fn right_on_a_loading_branch_steps_into_its_first_child_when_it_lands() {
    let mut t = T::single();
    t.reveal("Remote");
    let load = only_load(&t.k(Right));
    t.k(Right);
    t.k(Right);
    let out = t.finish(load.id, Some(&["Doc 1", "Doc 2"])).unwrap();
    assert_eq!(t.active(), "Doc 1", "a repeated Right is still one step");
    assert_eq!(out.reveal.as_deref(), Some("Doc 1"));
    assert!(!out.focus, "the tree never takes real focus for it");
}

#[test]
fn a_step_into_a_landed_load_reports_the_selection_it_makes() {
    let mut t = T::new("Remote?\nOther\n", Tree::single(true));
    let load = only_load(&t.k(Right));
    t.k(Right);
    let out = t.finish(load.id, Some(&["Child"])).unwrap();
    assert_eq!(t.active(), "Child");
    assert_eq!(
        t.selected(),
        ["Child"],
        "single automatic selects the row it steps into"
    );
    assert!(
        out.changes.selection,
        "and reports it, so the host's selection callback runs"
    );
}

#[test]
fn the_step_dies_when_focus_moves_leaves_or_the_branch_goes() {
    type Interrupt = fn(&mut T);
    let interrupts: [(&str, Interrupt); 4] = [
        ("another row", |t| {
            t.k(Down);
        }),
        ("a Tab exit", |t| {
            t.k(Tab);
        }),
        ("leaving and returning", |t| {
            t.tree.focus_left();
            t.reveal("Remote");
        }),
        ("a press elsewhere and back", |t| {
            t.click("Apple", PLAIN);
            t.click("Remote", PLAIN);
        }),
    ];
    for (name, interrupt) in interrupts {
        let mut t = T::single();
        t.reveal("Remote");
        let load = only_load(&t.k(Right));
        t.k(Right);
        interrupt(&mut t);
        let active = t.active();
        t.finish(load.id, Some(&["Doc 1"])).unwrap();
        assert_eq!(t.active(), active, "{name}: no step");
    }
}

#[test]
fn two_loads_complete_in_either_order() {
    let spec = "
A?
B?
C
";
    for a_first in [true, false] {
        let mut t = T::new(spec, Tree::single(false));
        let a = only_load(&t.apply(Input::Expand("A".into())));
        let b = only_load(&t.apply(Input::Expand("B".into())));
        let (one, two) = if a_first { (a, b) } else { (b, a) };
        let mut finish = |l: &LoadRequest<String>| {
            let child = format!("{}1", l.key);
            t.finish(l.id, Some(&[child.as_str()])).unwrap()
        };
        assert!(finish(&one).changes.expanded);
        assert!(finish(&two).changes.expanded);
        assert_eq!(t.shown(), ["+A <", "  A1", "+B", "  B1", "C"]);
    }
}

const ARCHIVE: &str = "
Archive?
Other
";

#[test]
fn deep_intent_continues_into_later_loads_until_an_explicit_close() {
    use ui_behaviors::tree::Kind;
    let mut t = T::new(ARCHIVE, Tree::single(false));
    let top = only_load(&t.km(Right, ALT));
    let accepted = t.tree.accepts(&t.files, top.id).unwrap();
    t.files.list("Archive", &["2023", "2024"]);
    for year in ["2023", "2024"] {
        t.files.nodes.get_mut(year).unwrap().kind = Kind::Unloaded;
    }
    let out = t.apply(Input::Finish {
        load: accepted,
        result: Loaded::Ok,
    });
    assert_eq!(
        keys(&out),
        ["2023", "2024"],
        "deep intent seeds loads below what landed"
    );
    assert!(
        out.announce
            .iter()
            .all(|a| !matches!(a, Announce::Loading(_)))
    );
    let (y23, y24) = (out.loads[0].clone(), out.loads[1].clone());
    t.finish(y23.id, Some(&["Jan"])).unwrap();
    assert_eq!(
        t.shown(),
        ["+Archive <", "  +2023", "    Jan", "  ~2024", "Other"],
        "a seeded load opens what it lands"
    );
    t.apply(Input::Collapse("Archive".into()));
    assert_eq!(
        t.finish(y24.id, Some(&["Feb"])),
        Err(Refused::Stale),
        "an explicit close revokes the loads deep intent seeded below it"
    );
    assert_eq!(t.installs, 1);
}

#[test]
fn deep_intent_never_retries_a_failure_but_an_explicit_expand_does() {
    let spec = "
Root
  Lazy?
";
    let mut t = T::new(spec, Tree::single(false));
    t.apply(Input::Expand("Root".into()));
    let load = only_load(&t.apply(Input::Expand("Lazy".into())));
    t.finish(load.id, None).unwrap();
    t.apply(Input::Collapse("Root".into()));
    let out = t.km(Right, ALT);
    assert!(
        out.loads.is_empty(),
        "the failed branch isn't retried by deep intent"
    );
    assert!(t.shown().contains(&"  xLazy".to_owned()), "{:?}", t.shown());
    assert_eq!(keys(&t.apply(Input::Expand("Lazy".into()))), ["Lazy"]);
}

#[test]
fn reveal_is_reported_only_when_the_active_row_changes() {
    let mut t = T::multiple();
    assert_eq!(t.k(Down).reveal.as_deref(), Some("Apple"));
    assert_eq!(t.k(Space).reveal, None);
    assert_eq!(t.k(Up).reveal.as_deref(), Some("Fruits"));
    assert_eq!(t.k(Up).reveal, None, "clamped: no move");
}

#[test]
fn disclosure_is_announced_for_the_active_row_by_any_path() {
    let mut t = T::single();
    t.reveal("Roots");
    assert_eq!(t.k(Right).announce, [Announce::Expanded("Roots".into())]);
    assert_eq!(t.k(Left).announce, [Announce::Collapsed("Roots".into())]);
    let out = t.apply(Input::Expand("Roots".into()));
    assert_eq!(
        out.announce,
        [Announce::Expanded("Roots".into())],
        "the app's too"
    );
    let out = t.apply(Input::Expand("Fruits".into()));
    assert!(out.announce.is_empty(), "not the active row");
    t.reveal("Kale");
    let out = t.apply(Input::Collapse("Vegetables".into()));
    assert_eq!(
        out.announce,
        [Announce::Collapsed("Vegetables".into())],
        "recovery"
    );
    t.tree.focus_left();
    let out = t.apply(Input::Expand("Vegetables".into()));
    assert!(out.announce.is_empty(), "nothing while focus is outside");
}

#[test]
fn the_rows_are_walked_again_only_when_what_shows_changed() {
    let mut t = T::single();
    t.k(Down);
    let walks = |t: &T| t.files.calls.children.get();
    t.files.calls.reset();
    t.k(Down);
    let one = walks(&t);
    t.files.calls.reset();
    t.reveal("Roots");
    t.files.calls.reset();
    t.k(Right);
    let two = walks(&t);
    assert_eq!(
        two,
        2 * one + 1,
        "a reshaping key walks twice: {one} then {two}"
    );
}

#[test]
fn set_selection_replaces_selection_without_focus_action_or_expansion() {
    let mut single = T::single();
    let out = single.apply(Input::SetSelection(vec![
        "Missing".into(),
        "Bitter melon".into(),
        "Beet".into(),
        "Apple".into(),
    ]));
    assert!(out.handled && out.changes.selection);
    assert!(!out.focus && out.action.is_none() && out.reveal.is_none() && !out.changes.expanded);
    assert_eq!(single.selected(), ["Beet"], "first reachable enabled key");
    assert!(
        !single.tree.is_expanded(&"Roots".to_owned()),
        "still collapsed"
    );

    let repeat = single.apply(Input::SetSelection(vec!["Beet".into()]));
    assert!(!repeat.changes.any(), "idempotent");

    let cleared = single.apply(Input::SetSelection(Vec::new()));
    assert!(cleared.changes.selection);
    assert!(single.selected().is_empty());

    let mut multi = T::multiple();
    let out = multi.apply(Input::SetSelection(vec![
        "Apple".into(),
        "Locked".into(),
        "Beet".into(),
        "Gone".into(),
    ]));
    assert!(out.changes.selection && !out.focus && out.action.is_none() && out.reveal.is_none());
    assert_eq!(multi.selected(), ["Apple", "Beet"]);
    assert_eq!(out.announce, [Announce::SelectedCount(2)]);

    let mut none = T::new(SIDEBAR, Tree::none());
    let out = none.apply(Input::SetSelection(vec!["Apple".into()]));
    assert!(!out.changes.any());
    assert!(none.selected().is_empty());
}

#[test]
fn set_selection_rejects_a_detached_key_whose_parent_does_not_list_it() {
    use std::borrow::Cow;
    use ui_behaviors::tree::{Kind, Outline, audit};

    struct Detached;
    impl Outline for Detached {
        type Key = &'static str;
        fn children(&self, parent: Option<&&'static str>) -> &[&'static str] {
            match parent {
                None => &["Root", "Valid"],
                Some(_) => &[],
            }
        }
        fn parent(&self, key: &&'static str) -> Option<&'static str> {
            match *key {
                "Detached" => Some("Root"),
                _ => None,
            }
        }
        fn label(&self, key: &&'static str) -> Cow<'_, str> {
            Cow::Borrowed(key)
        }
        fn kind(&self, key: &&'static str) -> Kind {
            match *key {
                "Root" => Kind::Branch,
                _ => Kind::Leaf,
            }
        }
    }

    assert_eq!(audit(&Detached), Ok(()));

    let mut single = Tree::single(false);
    let out = single.apply(&Detached, Input::SetSelection(vec!["Detached", "Valid"]));
    assert!(out.changes.selection);
    assert_eq!(single.selected(&Detached), ["Valid"]);

    let mut multi = Tree::multiple();
    let out = multi.apply(&Detached, Input::SetSelection(vec!["Detached", "Valid"]));
    assert!(out.changes.selection);
    assert_eq!(multi.selected(&Detached), ["Valid"]);
    assert_eq!(out.announce, [Announce::SelectedCount(1)]);
}

#[test]
fn set_selection_checks_membership_before_calling_disabled() {
    use std::borrow::Cow;
    use ui_behaviors::tree::{Kind, Outline, audit};

    struct Strict;
    impl Outline for Strict {
        type Key = &'static str;
        fn children(&self, parent: Option<&&'static str>) -> &[&'static str] {
            match parent {
                None => &["Ready"],
                Some(_) => &[],
            }
        }
        fn parent(&self, _: &&'static str) -> Option<&'static str> {
            None
        }
        fn label(&self, key: &&'static str) -> Cow<'_, str> {
            Cow::Borrowed(key)
        }
        fn disabled(&self, key: &&'static str) -> bool {
            assert_eq!(*key, "Ready", "disabled called on unknown key {key:?}");
            false
        }
        fn kind(&self, _: &&'static str) -> Kind {
            Kind::Leaf
        }
    }

    assert_eq!(audit(&Strict), Ok(()));
    let mut tree = Tree::single(false);
    let out = tree.apply(&Strict, Input::SetSelection(vec!["Missing", "Ready"]));
    assert!(out.changes.selection);
    assert_eq!(tree.selected(&Strict), ["Ready"]);
}

#[test]
fn distinct_trees_mint_distinct_load_ids() {
    let mut first = T::new("Old?\nNew?\n", Tree::single(false));
    let old = first.apply(Input::Expand("Old".into())).loads.clone();
    assert_eq!(old.len(), 1);

    let mut second = T::new("Old?\nNew?\n", Tree::single(false));
    let new = second.apply(Input::Expand("New".into())).loads.clone();
    assert_eq!(new.len(), 1);
    assert_ne!(old[0].id, new[0].id);
    assert_eq!(
        second.tree.accepts(&second.files, old[0].id),
        Err(Refused::Stale)
    );
}

#[test]
fn set_selection_stays_linear_on_a_deep_collapsed_chain_and_handles_depth_past_u16_max() {
    use std::borrow::Cow;
    use std::cell::Cell;
    use ui_behaviors::tree::{Kind, Outline};

    struct Chain {
        len: usize,
        root: [usize; 1],
        children: Vec<[usize; 1]>,
        parent_calls: Cell<usize>,
    }
    impl Chain {
        fn new(len: usize) -> Self {
            Chain {
                len,
                root: [0],
                children: (1..len).map(|i| [i]).collect(),
                parent_calls: Cell::new(0),
            }
        }
    }
    impl Outline for Chain {
        type Key = usize;
        fn children(&self, parent: Option<&usize>) -> &[usize] {
            match parent {
                None => &self.root,
                Some(&i) if i + 1 < self.len => &self.children[i],
                Some(_) => &[],
            }
        }
        fn parent(&self, key: &usize) -> Option<usize> {
            self.parent_calls.set(self.parent_calls.get() + 1);
            (*key > 0 && *key < self.len).then(|| *key - 1)
        }
        fn label(&self, key: &usize) -> Cow<'_, str> {
            Cow::Owned(key.to_string())
        }
        fn kind(&self, key: &usize) -> Kind {
            if *key + 1 < self.len {
                Kind::Branch
            } else {
                Kind::Leaf
            }
        }
    }

    // 10,000-node collapsed chain: selecting all keys must stay linear in `Outline::parent`.
    let chain = Chain::new(10_000);
    let mut multi = Tree::multiple();
    let out = multi.apply(&chain, Input::SetSelection((0..10_000).collect()));
    assert!(out.changes.selection);
    assert_eq!(out.announce, [Announce::SelectedCount(10_000)]);
    let calls = chain.parent_calls.get();
    assert!(
        calls <= 40_000,
        "bulk SetSelection on 10k-deep chain must be linear, got {calls} parent calls"
    );

    // Reachable leaf at depth 65,536 (past u16::MAX) is still selectable.
    let deep_len = (u16::MAX as usize) + 2;
    let deep = Chain::new(deep_len);
    let mut single = Tree::single(false);
    let leaf = deep_len - 1;
    let out = single.apply(&deep, Input::SetSelection(vec![leaf]));
    assert!(out.changes.selection);
    assert_eq!(single.selected(&deep), [leaf]);
}
