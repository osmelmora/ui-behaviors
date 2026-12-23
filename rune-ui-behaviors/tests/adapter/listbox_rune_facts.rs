use std::borrow::Cow;

use rune::rune_json::Value;
use rune::{Cx, El, Env, GrowthSpec, Key, KeyEvent, Mods, Runtime, ScrollSpec, col, el, row, text};

const FRAME: f64 = 1.0 / 60.0;

fn visuals(words: &str) -> El {
    row()
        .w_full()
        .h(20.0)
        .padding(2.0)
        .child(text(words.to_owned()))
}

fn option(name: &str, position: usize, size: usize) -> El {
    visuals(name)
        .key(format!("o/{name}"))
        .role("option")
        .label(name.to_owned())
        .focusable(true)
        .focus_selected(false)
        .position_in_set(position, size)
}

fn tree(view: fn(&(), &mut Cx<()>) -> El) -> Value {
    let mut rt = Runtime::new((), view, (300.0, 400.0), Env::default());
    rt.frame(0.0);
    rt.frame(FRAME);
    rt.accessibility_json()
}

fn find<'t>(v: &'t Value, key: &str) -> Option<&'t Value> {
    if v["key"] == key {
        return Some(v);
    }
    v["children"]
        .as_array()?
        .iter()
        .find_map(|child| find(child, key))
}

fn children(v: &Value) -> Vec<(String, String)> {
    let read = |n: &Value, field: &str| n[field].as_str().unwrap_or_default().to_owned();
    let kids = v["children"].as_array().into_iter().flatten();
    kids.map(|n| (read(n, "role"), read(n, "name"))).collect()
}

fn pair(role: &str, name: &str) -> (String, String) {
    (role.to_owned(), name.to_owned())
}

#[test]
fn a_keyed_group_with_a_label_reads_as_a_named_group_and_holds_its_options() {
    fn view(_: &(), _: &mut Cx<()>) -> El {
        let group = col()
            .key("g")
            .role("group")
            .label("Fruits")
            .child(visuals("Fruits").key("h").a11y_hidden())
            .child(option("Apple", 1, 3))
            .child(option("Banana", 2, 3));
        col()
            .key("lb")
            .role("listbox")
            .label("Produce")
            .focus_group()
            .child(group)
            .child(option("Leek", 3, 3))
    }
    let tree = tree(view);
    let list = find(&tree, "lb").unwrap();
    assert_eq!(
        children(list),
        [pair("group", "Fruits"), pair("list-box-option", "Leek")]
    );
    let group = find(&tree, "g").unwrap();
    assert_eq!(
        children(group),
        [
            pair("list-box-option", "Apple"),
            pair("list-box-option", "Banana")
        ],
        "the hidden header is out, and the group holds its options"
    );
    assert!(group.get("position").is_none());
    assert!(
        group
            .get("actions")
            .is_none_or(|a| !a.to_string().contains("focus"))
    );
    assert_eq!(
        group["setSize"], 3,
        "the group carries its options' set size"
    );
    assert_eq!(
        list["setSize"], 3,
        "and the listbox carries its own options'"
    );
    assert_eq!(find(&tree, "o/Banana").unwrap()["position"], 2);
    assert_eq!(find(&tree, "o/Leek").unwrap()["position"], 3);
    assert_eq!(
        find(&tree, "o/Apple").unwrap()["states"],
        rune::rune_json::json!(["unselected"]),
        "an option inside a group of a focus group reads its selected state"
    );
}

#[test]
fn a_group_named_by_a_hidden_element_takes_its_words() {
    fn view(_: &(), _: &mut Cx<()>) -> El {
        let group = col()
            .key("g")
            .role("group")
            .labelled_by("h")
            .child(visuals("Fruits").key("h").a11y_hidden())
            .child(option("Apple", 1, 1));
        col()
            .key("lb")
            .role("listbox")
            .label("Produce")
            .child(group)
    }
    let tree = tree(view);
    assert_eq!(find(&tree, "g").unwrap()["name"], "Fruits");
    assert!(find(&tree, "h").is_none());
}

#[test]
fn presentation_roles_and_hidden_rows_read_nothing_of_their_own_and_a_keyed_separator_is_a_splitter()
 {
    fn view(_: &(), _: &mut Cx<()>) -> El {
        col()
            .key("lb")
            .role("listbox")
            .label("Produce")
            .child(visuals("Box words").key("box").role("presentation"))
            .child(text("Text words").key("text").role("presentation"))
            .child(el().key("rule").role("separator").w_full().h(1.0))
            .child(visuals("Hidden").key("hidden").a11y_hidden())
            .child(visuals("Plain").key("plain"))
            .child(option("Apple", 1, 1))
    }
    let tree = tree(view);
    let list = find(&tree, "lb").unwrap();
    assert_eq!(
        children(list),
        [
            pair("label", "Box words"),
            pair("splitter", ""),
            pair("group", ""),
            pair("list-box-option", "Apple")
        ],
        "a presentation box leaves its words to the list, a presentation text leaves nothing, \
         a keyed separator reads as a splitter, a hidden row is gone, and a keyed plain box \
         reads as an unnamed group. Rune `272a23c` left out every separator that didn't drag"
    );
    for gone in ["box", "text", "hidden"] {
        assert!(find(&tree, gone).is_none(), "{gone}");
    }
}

#[test]
fn a_heading_around_hidden_visuals_reads_its_label_once() {
    fn view(_: &(), _: &mut Cx<()>) -> El {
        col()
            .key("lb")
            .role("listbox")
            .label("Produce")
            .child(
                visuals("Fruits")
                    .key("bare")
                    .role("heading")
                    .label("Fruits"),
            )
            .child(
                col()
                    .key("wrapped")
                    .role("heading")
                    .label("Nuts")
                    .child(visuals("Nuts").a11y_hidden()),
            )
    }
    let tree = tree(view);
    let bare = find(&tree, "bare").unwrap();
    assert_eq!(
        children(bare),
        [pair("label", "Fruits")],
        "a heading over a kit's box reads the words a second time inside it"
    );
    let wrapped = find(&tree, "wrapped").unwrap();
    assert_eq!(
        (&wrapped["role"], &wrapped["name"]),
        (&"heading".into(), &"Nuts".into())
    );
    assert!(wrapped.get("children").is_none());
}

#[test]
fn a_heading_row_of_virtual_rows_takes_no_place_and_options_keep_their_own() {
    fn view(_: &(), _: &mut Cx<()>) -> El {
        let row = |_: &(), i: usize| -> El {
            match i {
                0 => col().role("heading").label("Fruits").h(20.0),
                i => text(format!("Item {i}"))
                    .role("option")
                    .h(20.0)
                    .position_in_set(i, 3),
            }
        };
        let viewport = ScrollSpec {
            stick_bottom: false,
        };
        col().size(300.0, 200.0).scroll(viewport).child(
            col()
                .key("lb")
                .role("listbox")
                .label("Produce")
                .growth(GrowthSpec::default())
                .virtual_rows(4, 20.0, |_: &(), i| Cow::Owned(format!("r{i}")), row),
        )
    }
    let tree = tree(view);
    let heading = find(&tree, "r0").unwrap();
    assert_eq!(heading["role"], "heading");
    assert!(heading.get("position").is_none());
    assert_eq!(find(&tree, "r1").unwrap()["position"], 1);
    assert_eq!(find(&tree, "r3").unwrap()["position"], 3);
    assert_eq!(find(&tree, "lb").unwrap()["setSize"], 3);
}

struct Native {
    focused: Vec<String>,
}

fn native(_: &Native, _: &mut Cx<Native>) -> El {
    let header = visuals("Soft fruit").key("h").a11y_hidden();
    let group = col()
        .key("g")
        .role("group")
        .label("Soft fruit")
        .child(header)
        .child(option("Blueberry", 2, 3))
        .child(option("Cherry", 3, 3));
    let before = el()
        .key("before")
        .role("button")
        .label("Before")
        .focusable(true)
        .size(40.0, 20.0);
    col().child(before).child(
        col()
            .key("lb")
            .role("listbox")
            .label("Produce")
            .focus_group()
            .w(200.0)
            .child(option("Apple", 1, 3))
            .child(el().key("rule").role("separator").w_full().h(1.0))
            .child(group),
    )
}

fn focused<S>(rt: &Runtime<S>) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key)
}

#[test]
fn a_focus_group_moves_and_type_selects_over_options_in_groups_only() {
    let mut rt = Runtime::new(
        Native {
            focused: Vec::new(),
        },
        native,
        (300.0, 300.0),
        Env::default(),
    );
    rt.frame(0.0);
    rt.update(|_, tx| tx.focus("before", true));
    rt.frame(FRAME);
    let mut press = |key: Key| {
        rt.key(KeyEvent {
            key,
            mods: Mods::default(),
        });
        rt.frame(FRAME);
        let now = focused(&rt).unwrap_or_default();
        rt.state.focused.push(now);
    };
    for key in [
        Key::Tab,
        Key::Down,
        Key::Down,
        Key::Down,
        Key::Up,
        Key::End,
        Key::Home,
    ] {
        press(key);
    }
    assert_eq!(
        rt.state.focused,
        [
            "o/Apple",
            "o/Blueberry",
            "o/Cherry",
            "o/Apple",
            "o/Cherry",
            "o/Cherry",
            "o/Apple"
        ],
        "past the separator and the header into the group, wrapping at the ends"
    );
    rt.state.focused.clear();
    let mut typed = |text: &str| {
        rt.frame(1.5);
        rt.key(KeyEvent {
            key: Key::Text(text.into()),
            mods: Mods::default(),
        });
        rt.frame(FRAME);
        focused(&rt).unwrap_or_default()
    };
    assert_eq!(typed("b"), "o/Blueberry");
    assert_eq!(typed("a"), "o/Apple");
    assert_eq!(
        typed("s"),
        "o/Apple",
        "only the header starts with \"s\": focus stays"
    );
}

#[test]
fn a_press_on_a_row_with_no_handler_blurs_as_one_on_the_lists_padding() {
    let mut rt = Runtime::new(
        Native {
            focused: Vec::new(),
        },
        native,
        (300.0, 300.0),
        Env::default(),
    );
    rt.frame(0.0);
    rt.update(|_, tx| tx.focus("o/Blueberry", true));
    rt.frame(FRAME);
    assert_eq!(focused(&rt).as_deref(), Some("o/Blueberry"));
    let header = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("h"))
        .unwrap()
        .rect;
    let (x, y) = (header[0] + 10.0, header[1] + header[3] / 2.0);
    rt.pointer_move(x, y);
    rt.frame(FRAME);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(FRAME);
    assert_eq!(focused(&rt), None);
}

struct Regrouped {
    grouped: bool,
    returns_focus: bool,
}

fn regrouped(s: &Regrouped, _: &mut Cx<Regrouped>) -> El {
    let banana = option("Banana", 2, 2);
    let banana = match s.returns_focus {
        true => banana.focus_return("o/Banana"),
        false => banana,
    };
    let rows = [option("Apple", 1, 2), banana];
    let list = col()
        .key("lb")
        .role("listbox")
        .label("Produce")
        .focus_group();
    match s.grouped {
        true => list.child(col().key("g").role("group").label("Fruit").children(rows)),
        false => list.children(rows),
    }
}

#[test]
fn a_focused_row_moved_into_a_group_keeps_focus_only_by_returning_it_to_its_own_key() {
    for returns_focus in [false, true] {
        let state = Regrouped {
            grouped: false,
            returns_focus,
        };
        let mut rt = Runtime::new(state, regrouped, (300.0, 300.0), Env::default());
        rt.frame(0.0);
        rt.update(|_, tx| tx.focus("o/Banana", true));
        rt.frame(FRAME);
        assert_eq!(focused(&rt).as_deref(), Some("o/Banana"));
        rt.update(|s, _| s.grouped = true);
        rt.frame(FRAME);
        let kept = returns_focus.then_some("o/Banana");
        assert_eq!(
            focused(&rt).as_deref(),
            kept,
            "focus_return: {returns_focus}"
        );
    }
}
