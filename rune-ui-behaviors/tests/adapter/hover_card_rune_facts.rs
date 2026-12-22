use rune::{Align, Cx, El, Env, Key, KeyEvent, Mods, Runtime, Side, Transition, Tx, col, el, text};

const FRAME: f64 = 1.0 / 60.0;

#[derive(Default)]
struct S {
    open: bool,
    returns: bool,
    left: f32,
    hovers: Vec<(&'static str, bool)>,
}

fn link(key: &str, name: &str) -> El {
    el().key(key)
        .role("link")
        .label(name)
        .focusable(true)
        .size(80.0, 20.0)
}

fn view(s: &S, _: &mut Cx<S>) -> El {
    let trigger = link("ada", "@ada")
        .on_hover_change(|s: &mut S, inside: bool, _: &mut Tx| s.hovers.push(("ada", inside)));
    let page = col()
        .key("page")
        .w_full()
        .h_full()
        .pt(40.0)
        .pl(s.left)
        .gap(40.0)
        .child(link("before", "Before"))
        .child(trigger)
        .child(link("after", "After"));
    let mut root = el().key("root").w_full().h_full().child(page);
    if s.open {
        let card = col()
            .key("card")
            .focusable(true)
            .tab_index(-1)
            .size(200.0, 80.0)
            .transition(Transition::none())
            .anchored_fit("ada", Side::Bottom, Align::Center, 4.0)
            .on_hover_change(|s: &mut S, inside: bool, _: &mut Tx| s.hovers.push(("card", inside)))
            .child(text("Ada Lovelace").key("card/name"))
            .child(link("card/profile", "View profile"));
        root = root.child(match s.returns {
            true => card.focus_return("ada"),
            false => card,
        });
    }
    root
}

fn runtime(open: bool, returns: bool) -> Runtime<S> {
    runtime_at(open, returns, 40.0)
}

fn runtime_at(open: bool, returns: bool, left: f32) -> Runtime<S> {
    let state = S {
        open,
        returns,
        left,
        ..S::default()
    };
    let mut rt = Runtime::new(state, view, (480.0, 360.0), Env::default());
    rt.frame(0.0);
    rt.frame(FRAME);
    rt
}

fn rect(rt: &Runtime<S>, key: &str) -> [f32; 4] {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
        .unwrap_or_else(|| panic!("no element keyed {key:?}"))
        .rect
}

fn center(rt: &Runtime<S>, key: &str) -> (f32, f32) {
    let [x, y, w, h] = rect(rt, key);
    (x + w / 2.0, y + h / 2.0)
}

fn move_onto(rt: &mut Runtime<S>, key: &str) -> Vec<(&'static str, bool)> {
    let point = center(rt, key);
    move_to(rt, point)
}

fn move_to(rt: &mut Runtime<S>, (x, y): (f32, f32)) -> Vec<(&'static str, bool)> {
    rt.state.hovers.clear();
    rt.pointer_move(x, y);
    rt.frame(FRAME);
    std::mem::take(&mut rt.state.hovers)
}

fn focused(rt: &Runtime<S>) -> String {
    rt.elements()
        .into_iter()
        .filter(|e| e.focused)
        .map(|e| {
            let ring = if e.focus_visible { "(ring)" } else { "" };
            format!("{}{ring}", e.key.unwrap_or_default())
        })
        .collect::<Vec<_>>()
        .join(",")
}

fn node<'t>(tree: &'t rune::rune_json::Value, key: &str) -> Option<&'t rune::rune_json::Value> {
    if tree["key"] == key {
        return Some(tree);
    }
    let children = tree["children"].as_array()?;
    children.iter().find_map(|child| node(child, key))
}

#[test]
fn hover_changes_arrive_in_the_frame_the_pointer_crosses_the_gap_with_no_delay_of_their_own() {
    let mut rt = runtime(true, false);
    assert_eq!(move_onto(&mut rt, "ada"), [("ada", true)]);
    let [x, y, w, h] = rect(&rt, "ada");
    let gap = (x + w / 2.0, y + h + 2.0);
    assert_eq!(move_to(&mut rt, gap), [("ada", false)]);
    assert_eq!(move_onto(&mut rt, "card"), [("card", true)]);
    assert_eq!(
        move_onto(&mut rt, "card/profile"),
        [],
        "a link inside the card is part of its hover"
    );
    let mut back = move_onto(&mut rt, "ada");
    back.sort();
    assert_eq!(back, [("ada", true), ("card", false)]);
}

#[test]
fn an_anchored_fit_card_sits_below_its_trigger_centered_four_points_away_inside_the_window() {
    for (left, card_x) in [(240.0, 180.0), (40.0, 8.0)] {
        let rt = runtime_at(true, false, left);
        let [x, y, w, h] = rect(&rt, "ada");
        assert_eq!((x, y, w, h), (left, 100.0, 80.0, 20.0));
        let [cx, cy, cw, _] = rect(&rt, "card");
        assert_eq!(cy, y + h + 4.0, "left {left}");
        assert_eq!(cw, 200.0);
        assert_eq!(
            cx, card_x,
            "centered under the trigger, else shifted to 8 points inside the window"
        );
    }
}

#[test]
fn a_link_trigger_reads_its_role_and_name_and_nothing_of_the_card() {
    for open in [false, true] {
        let rt = runtime(open, false);
        let tree = rt.accessibility_json();
        let trigger = node(&tree, "ada").expect("the trigger is in the tree");
        assert_eq!(trigger["role"], "link", "open: {open}");
        assert_eq!(trigger["name"], "@ada", "open: {open}");
        for field in ["hasPopup", "controls", "description", "states"] {
            assert_eq!(trigger.get(field), None, "{field}, open: {open}");
        }
    }
}

#[test]
fn a_keyed_card_with_no_role_reads_as_an_unnamed_group_holding_its_content() {
    let rt = runtime(true, false);
    let tree = rt.accessibility_json();
    let card = node(&tree, "card").expect("the card is in the tree");
    assert_eq!(card["role"], "group");
    assert_eq!(card.get("name"), None);
    let profile = node(card, "card/profile").expect("its link reads under it");
    assert_eq!(
        (&profile["role"], &profile["name"]),
        (&"link".into(), &"View profile".into())
    );
}

#[test]
fn focus_in_a_card_that_unmounts_goes_to_its_trigger_only_through_focus_return() {
    for (returns, lands) in [(true, "ada(ring)"), (false, "after(ring)")] {
        let mut rt = runtime(true, returns);
        rt.update(|_, tx| tx.focus("card/profile", true));
        rt.frame(FRAME);
        assert_eq!(focused(&rt), "card/profile(ring)");
        rt.update(|s: &mut S, _| s.open = false);
        rt.frame(FRAME);
        rt.frame(FRAME);
        assert_eq!(focused(&rt), lands, "focus_return: {returns}");
    }
}

#[test]
fn tab_from_a_link_trigger_reaches_its_on_key_before_rune_moves_focus() {
    #[derive(Default)]
    struct T {
        heard: Vec<String>,
    }
    fn view(_: &T, _: &mut Cx<T>) -> El {
        col()
            .key("root")
            .child(link("before", "Before"))
            .child(
                link("ada", "@ada").on_key(|s: &mut T, ev: &KeyEvent, _: &mut Tx| {
                    s.heard
                        .push(format!("{:?} shift={}", ev.key, ev.mods.shift));
                    true
                }),
            )
            .child(link("after", "After"))
    }
    let mut rt = Runtime::new(T::default(), view, (480.0, 360.0), Env::default());
    rt.frame(0.0);
    rt.update(|_, tx| tx.focus("ada", true));
    rt.frame(FRAME);
    for shift in [false, true] {
        let mods = Mods {
            shift,
            ..Mods::default()
        };
        rt.key(KeyEvent {
            key: Key::Tab,
            mods,
        });
        rt.frame(FRAME);
    }
    assert_eq!(rt.state.heard, ["Tab shift=false", "Tab shift=true"]);
    let focused: Vec<_> = (rt.elements().into_iter())
        .filter(|e| e.focused)
        .filter_map(|e| e.key)
        .collect();
    assert_eq!(focused, ["ada"], "a consumed Tab moves no focus");
}

#[test]
fn focus_in_a_surface_swapped_inside_a_kept_holder_goes_where_tx_focus_says_else_to_the_new_surface()
 {
    struct H {
        shows: &'static str,
    }
    fn surface(scope: &'static str) -> El {
        let surface = col()
            .key(format!("{scope}-popup"))
            .focusable(true)
            .tab_index(-1)
            .size(200.0, 80.0)
            .focus_return("holder")
            .child(link(&format!("{scope}/profile"), "View profile"));
        match scope {
            "ada" => surface.child(link("ada/posts", "Posts")),
            _ => surface,
        }
    }
    fn view(s: &H, _: &mut Cx<H>) -> El {
        let holder = el()
            .key("holder")
            .focus_return("ada")
            .child(surface(s.shows));
        col()
            .key("root")
            .child(link("ada", "@ada"))
            .child(link("grace", "@grace"))
            .child(holder)
    }
    let cases = [
        ("ada/profile", Some("grace/profile"), "grace/profile"),
        ("ada/posts", Some("grace/posts"), "grace-popup"),
        ("ada/posts", None, "grace-popup"),
    ];
    for (from, asked, lands) in cases {
        let mut rt = Runtime::new(H { shows: "ada" }, view, (480.0, 360.0), Env::default());
        rt.frame(0.0);
        rt.update(move |_, tx| tx.focus(from, true));
        rt.frame(FRAME);
        rt.update(move |s: &mut H, tx| {
            s.shows = "grace";
            if let Some(key) = asked {
                tx.focus(key, true);
            }
        });
        rt.frame(FRAME);
        rt.frame(FRAME);
        let focused: Vec<Option<String>> = (rt.elements().into_iter())
            .filter(|e| e.focused)
            .map(|e| e.key)
            .collect();
        assert_eq!(
            focused,
            vec![Some(lands.to_owned())],
            "{from} asked {asked:?}"
        );
    }
}
