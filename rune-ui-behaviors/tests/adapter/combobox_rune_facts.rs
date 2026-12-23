use rune::rune_a11y::{Action as Ak, ActionData};
use rune::rune_json::Value;
use rune::{Key, KeyEvent, Mods, Runtime};

const FRAME: f64 = 1.0 / 60.0;

fn key<S: 'static>(rt: &mut Runtime<S>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    rt.frame(FRAME);
}

fn shift<S: 'static>(rt: &mut Runtime<S>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods {
            shift: true,
            ..Mods::default()
        },
    });
    rt.frame(FRAME);
}

fn typed<S: 'static>(rt: &mut Runtime<S>, text: &str) {
    for c in text.chars() {
        key(rt, Key::Text(c.to_string()));
    }
}

fn focus<S: 'static>(rt: &mut Runtime<S>, key: &'static str) {
    rt.update(move |_, tx| tx.focus(key, true));
    rt.frame(FRAME);
}

fn focused<S: 'static>(rt: &Runtime<S>) -> String {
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

fn rect<S: 'static>(rt: &Runtime<S>, key: &str) -> [f32; 4] {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
        .unwrap_or_else(|| panic!("no element keyed {key}"))
        .rect
}

fn mounted<S: 'static>(rt: &Runtime<S>, key: &str) -> bool {
    rt.elements()
        .into_iter()
        .any(|e| e.key.as_deref() == Some(key) && !e.exiting)
}

fn press_down<S: 'static>(rt: &mut Runtime<S>, key: &str) -> (f32, f32) {
    let r = rect(rt, key);
    let at = (r[0] + 2.0, r[1] + 2.0);
    rt.pointer_down(at.0, at.1);
    rt.frame(FRAME);
    at
}

fn press_up<S: 'static>(rt: &mut Runtime<S>, at: (f32, f32)) {
    rt.pointer_up(at.0, at.1);
    rt.frame(FRAME);
}

fn find<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    if v["key"] == key {
        return Some(v);
    }
    v["children"].as_array()?.iter().find_map(|c| find(c, key))
}

fn node<S: 'static>(rt: &Runtime<S>, key: &str) -> Value {
    find(&rt.accessibility_json(), key)
        .unwrap_or_else(|| panic!("no node keyed {key}"))
        .clone()
}

fn with_role<'a>(v: &'a Value, role: &str, out: &mut Vec<&'a Value>) {
    if v["role"] == role {
        out.push(v);
    }
    for child in v["children"].as_array().into_iter().flatten() {
        with_role(child, role, out);
    }
}

fn states(v: &Value) -> Vec<&str> {
    v["states"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

fn actions(v: &Value) -> Vec<&str> {
    v["actions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

fn announced<S: 'static>(rt: &Runtime<S>) -> Vec<(String, Vec<String>)> {
    let tree = rt.accessibility_json();
    let mut status = Vec::new();
    with_role(&tree, "status", &mut status);
    status
        .into_iter()
        .map(|n| {
            let name = n["name"].as_str().unwrap_or_default().to_owned();
            (name, states(n).into_iter().map(str::to_owned).collect())
        })
        .collect()
}

mod text {
    use super::*;
    use rune::{Align, Cx, El, Env, Side, TextEdit, TextStyle, Transition, col, el, text_input};

    const OPTIONS: [&str; 3] = ["Apple", "Apricot", "Banana"];

    #[derive(Default)]
    struct S {
        q: TextEdit,
        open: bool,
        changes: Vec<String>,
        submits: Vec<String>,
        enter: Enter,
    }

    #[derive(Clone, Copy, Default, PartialEq)]
    enum Enter {
        #[default]
        ReplaceAndConsume,
        ReplaceAndPass,
        Editor,
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let field = text_input(&s.q, TextStyle::new(14.0, 400.0))
            .single_line()
            .key("cb")
            .label("Fruit")
            .size(200.0, 24.0)
            .on_edit(|s: &mut S| &mut s.q)
            .on_input_change(|s: &mut S, _| {
                let pristine = s.q.is_pristine();
                s.changes.push(format!("{} pristine={pristine}", s.q.text));
                s.open = true;
            })
            .on_input_key(|s: &mut S, ev: &KeyEvent, _| match (s.enter, &ev.key) {
                (Enter::ReplaceAndConsume, Key::Enter) => {
                    s.q.replace_text("Apricot");
                    s.open = false;
                    true
                }
                (Enter::ReplaceAndPass, Key::Enter) => {
                    s.q.replace_text("Banana");
                    false
                }
                _ => false,
            })
            .on_submit(|s: &mut S, _| s.submits.push(s.q.text.clone()));
        let mut root = col().w_full().h_full().child(field);
        if s.open {
            let rows = (0..OPTIONS.len()).map(|i| {
                el().key(format!("o{i}"))
                    .role("option")
                    .label(OPTIONS[i])
                    .size(200.0, 20.0)
                    .on_press(move |s: &mut S| {
                        s.q.replace_text(OPTIONS[i]);
                        s.open = false;
                    })
            });
            root = root.child(
                col()
                    .key("lb")
                    .role("listbox")
                    .label("Fruit")
                    .preserve_focus_on_press(true)
                    .anchored("cb", Side::Bottom, Align::Start, 2.0)
                    .transition(Transition::none())
                    .children(rows),
            );
        }
        root
    }

    fn runtime(enter: Enter) -> Runtime<S> {
        let app = S {
            enter,
            ..S::default()
        };
        let mut rt = Runtime::new(app, view, (400.0, 300.0), Env::default());
        rt.frame(0.0);
        focus(&mut rt, "cb");
        rt
    }

    #[test]
    fn replace_text_in_a_consuming_key_handler_commits_at_the_end_with_no_change() {
        let mut rt = runtime(Enter::ReplaceAndConsume);
        typed(&mut rt, "ap");
        assert!(!rt.state.q.is_pristine(), "typing is a user edit");
        let before = rt.state.changes.len();
        key(&mut rt, Key::Enter);
        assert_eq!(rt.state.q.text, "Apricot");
        assert_eq!(rt.state.q.range(), (7, 7), "the caret is at the end");
        assert!(rt.state.q.is_pristine(), "replace_text is the app's write");
        assert_eq!(rt.state.changes.len(), before, "no change fires");
        assert!(
            rt.state.submits.is_empty(),
            "the consumed Enter submits nothing"
        );
        assert_eq!(focused(&rt), "cb(ring)");
        typed(&mut rt, "s");
        assert_eq!(
            rt.state.q.text, "Apricots",
            "the next character lands at the end"
        );
    }

    #[test]
    fn replace_text_then_passing_enter_on_submits_the_new_text_with_no_change() {
        let mut rt = runtime(Enter::ReplaceAndPass);
        typed(&mut rt, "b");
        let before = rt.state.changes.len();
        key(&mut rt, Key::Enter);
        assert_eq!(rt.state.submits, ["Banana"]);
        assert_eq!(rt.state.changes.len(), before);
    }

    #[test]
    fn enter_the_handler_leaves_alone_submits_the_field() {
        let mut rt = runtime(Enter::Editor);
        typed(&mut rt, "b");
        key(&mut rt, Key::Enter);
        assert_eq!(rt.state.submits, ["b"]);
    }

    #[test]
    fn replace_text_from_a_row_press_keeps_the_field_focused_and_drops_its_ring() {
        let mut rt = runtime(Enter::Editor);
        typed(&mut rt, "b");
        let before = rt.state.changes.len();
        let at = press_down(&mut rt, "o2");
        assert_eq!(
            focused(&rt),
            "cb",
            "the press keeps focus and takes the ring"
        );
        assert_eq!(rt.state.q.text, "b", "nothing fires on the way down");
        press_up(&mut rt, at);
        assert_eq!(rt.state.q.text, "Banana");
        assert_eq!(rt.state.q.range(), (6, 6));
        assert!(rt.state.q.is_pristine());
        assert_eq!(
            rt.state.changes.len(),
            before,
            "a press handler's write is no change"
        );
        assert_eq!(focused(&rt), "cb");
    }

    #[test]
    fn is_pristine_inside_the_change_callback_reads_the_state_before_the_edit() {
        let mut rt = runtime(Enter::Editor);
        rt.update(|s, _| s.q.replace_text("Ban"));
        rt.frame(FRAME);
        typed(&mut rt, "x");
        assert_eq!(rt.state.changes, ["Banx pristine=true"]);
        assert!(
            !rt.state.q.is_pristine(),
            "the edit is marked once the callback returns"
        );
    }

    #[test]
    fn a_write_outside_the_editor_fires_no_change() {
        let mut rt = runtime(Enter::Editor);
        rt.update(|s, _| s.q.replace_text("zzz"));
        rt.frame(FRAME);
        assert!(rt.state.changes.is_empty());
        assert_eq!(node(&rt, "cb")["value"], "zzz");
    }

    #[test]
    fn a_marked_edited_write_with_a_selected_suffix_is_replaced_by_the_next_character() {
        let mut rt = runtime(Enter::Editor);
        rt.update(|s, _| {
            s.q.replace_text("apricot");
            s.q.set_selection(2, 7);
            s.q.mark_edited();
        });
        rt.frame(FRAME);
        assert!(!rt.state.q.is_pristine());
        assert_eq!(rt.state.q.range(), (2, 7));
        assert!(rt.state.changes.is_empty(), "the write itself is no change");
        typed(&mut rt, "p");
        assert_eq!(
            rt.state.q.text, "app",
            "typing replaces the selected suffix"
        );
        assert_eq!(rt.state.q.range(), (3, 3));
        assert_eq!(rt.state.changes.len(), 1);
    }

    #[test]
    fn backspace_over_a_selected_suffix_removes_the_suffix_only() {
        let mut rt = runtime(Enter::Editor);
        rt.update(|s, _| {
            s.q.replace_text("apricot");
            s.q.set_selection(2, 7);
            s.q.mark_edited();
        });
        rt.frame(FRAME);
        key(&mut rt, Key::Backspace);
        assert_eq!(rt.state.q.text, "ap");
        assert_eq!(rt.state.changes.len(), 1);
    }

    #[test]
    fn select_all_then_a_character_is_one_change_to_a_shorter_text() {
        let mut rt = runtime(Enter::Editor);
        typed(&mut rt, "apple");
        let before = rt.state.changes.len();
        key(&mut rt, Key::Command('a'));
        key(&mut rt, Key::Text("b".into()));
        assert_eq!(rt.state.q.text, "b");
        assert_eq!(rt.state.q.range(), (1, 1));
        assert_eq!(rt.state.changes.len(), before + 1);
    }

    #[test]
    fn cut_and_undo_each_fire_one_change() {
        let mut rt = runtime(Enter::Editor);
        typed(&mut rt, "apple");
        key(&mut rt, Key::Command('a'));
        let before = rt.state.changes.len();
        key(&mut rt, Key::Command('x'));
        assert_eq!(rt.state.q.text, "");
        assert_eq!(rt.state.changes.len(), before + 1, "cut is a change");
        key(&mut rt, Key::Command('z'));
        assert_eq!(rt.state.q.text, "apple");
        assert_eq!(rt.state.changes.len(), before + 2, "undo is a change");
    }

    /// Their edits run together, and the poll Rune runs again in that frame, after them, sees
    /// all of them. Rune `272a23c` ran no second poll.
    #[test]
    fn keys_queued_for_one_frame_all_run_after_that_frames_poll() {
        static POLLS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
        let mut rt = runtime(Enter::Editor);
        rt.poll = Some(|s: &mut S, _, _| {
            POLLS.lock().unwrap().push(s.q.text.clone());
            false
        });
        rt.key(KeyEvent {
            key: Key::Text("a".into()),
            mods: Mods::default(),
        });
        rt.key(KeyEvent {
            key: Key::Text("b".into()),
            mods: Mods::default(),
        });
        rt.frame(FRAME);
        rt.frame(FRAME);
        assert_eq!(*POLLS.lock().unwrap(), ["", "ab", "ab"]);
    }
}

mod editor_access {
    use super::*;
    use rune::{Cx, El, Env, TextEdit, TextStyle, col, text_input};

    #[derive(Debug, PartialEq)]
    enum Seen {
        Access(String, (usize, usize)),
        Key,
        Change(String),
    }

    #[derive(Default)]
    struct S {
        q: TextEdit,
        seen: Vec<Seen>,
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let field = text_input(&s.q, TextStyle::new(14.0, 400.0))
            .single_line()
            .key("cb")
            .label("Fruit")
            .size(200.0, 24.0)
            .on_edit(|s: &mut S| {
                s.seen.push(Seen::Access(s.q.text.clone(), s.q.range()));
                &mut s.q
            })
            .on_input_key(|s: &mut S, _: &KeyEvent, _| {
                s.seen.push(Seen::Key);
                false
            })
            .on_input_change(|s: &mut S, _| s.seen.push(Seen::Change(s.q.text.clone())));
        col().w_full().h_full().child(field)
    }

    fn holding(text: &str) -> Runtime<S> {
        let mut rt = Runtime::new(S::default(), view, (400.0, 300.0), Env::default());
        rt.frame(0.0);
        focus(&mut rt, "cb");
        typed(&mut rt, text);
        rt.state.seen.clear();
        rt
    }

    fn queue(rt: &mut Runtime<S>, key: Key) {
        rt.key(KeyEvent {
            key,
            mods: Mods::default(),
        });
    }

    fn set_value(rt: &mut Runtime<S>, text: &str) {
        let value = ActionData::Value(text.into());
        assert!(rt.accessibility_action("cb", Ak::SetValue, Some(value)));
    }

    type Before = (String, (usize, usize));

    fn field_before_each_change(seen: &[Seen]) -> Vec<(Before, String)> {
        let mut out = Vec::new();
        for (at, change) in seen.iter().enumerate() {
            let Seen::Change(after) = change else {
                continue;
            };
            let before = seen[..at].iter().rev().find_map(|seen| match seen {
                Seen::Access(text, range) if text != after => Some((text.clone(), *range)),
                _ => None,
            });
            out.push((before.expect("an access before the change"), after.clone()));
        }
        out
    }

    #[test]
    fn a_paste_runs_no_key_handler_and_its_accessor_sees_the_selection_it_replaces() {
        let mut rt = holding("cherry");
        queue(&mut rt, Key::Command('a'));
        rt.paste("c");
        rt.frame(0.016);
        let seen = &rt.state.seen;
        let keys = seen.iter().filter(|seen| **seen == Seen::Key).count();
        assert_eq!(
            keys, 1,
            "the select-all ran the key handler, the paste did not"
        );
        assert_eq!(
            field_before_each_change(seen),
            [(("cherry".to_owned(), (0, 6)), "c".to_owned())],
            "the accessor ran after the select-all and before the paste changed the text"
        );
    }

    #[test]
    fn before_each_change_the_accessor_sees_the_field_as_that_change_finds_it() {
        type Act = fn(&mut Runtime<S>);
        type Change = (&'static str, (usize, usize), &'static str);
        let cases: [(&str, &str, Act, &[Change]); 3] = [
            (
                "two values an assistive technology sets with no frame between",
                "",
                |rt| {
                    set_value(rt, "ba");
                    set_value(rt, "b");
                },
                &[("", (0, 0), "ba"), ("ba", (2, 2), "b")],
            ),
            (
                "select-all, cut, undo",
                "banx",
                |rt| {
                    queue(rt, Key::Command('a'));
                    queue(rt, Key::Command('x'));
                    queue(rt, Key::Command('z'));
                },
                &[("banx", (0, 4), ""), ("", (0, 0), "banx")],
            ),
            (
                "a character, then Backspace",
                "b",
                |rt| {
                    queue(rt, Key::Text("l".into()));
                    queue(rt, Key::Backspace);
                },
                &[("b", (1, 1), "bl"), ("bl", (2, 2), "b")],
            ),
        ];
        for (name, text, act, changes) in cases {
            let mut rt = holding(text);
            act(&mut rt);
            rt.frame(0.016);
            let expected: Vec<(Before, String)> = changes
                .iter()
                .map(|(before, range, after)| (((*before).to_owned(), *range), (*after).to_owned()))
                .collect();
            assert_eq!(field_before_each_change(&rt.state.seen), expected, "{name}");
        }
    }
}

mod virtual_rows {
    use super::*;
    use rune::{
        Align, Cx, El, Env, GrowthSpec, ScrollSpec, Side, TextEdit, TextStyle, Transition, col, el,
        text_input,
    };

    const ROWS: usize = 200;
    const ROW: f32 = 20.0;

    #[derive(Default)]
    struct S {
        q: TextEdit,
        active: usize,
        reveal: bool,
        pinned: bool,
        presses: Vec<usize>,
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let descendant = match s.pinned {
            true => "pin".to_owned(),
            false => format!("o{}", s.active),
        };
        let field = text_input(&s.q, TextStyle::new(14.0, 400.0))
            .single_line()
            .key("cb")
            .label("Fruit")
            .size(200.0, 24.0)
            .expanded(true)
            .active_descendant(descendant)
            .on_edit(|s: &mut S| &mut s.q)
            .on_input_key(|s: &mut S, ev: &KeyEvent, tx| {
                s.active = match ev.key {
                    Key::Down => s.active + 1,
                    Key::PageDown => s.active + 100,
                    _ => return false,
                }
                .min(ROWS - 1);
                if s.reveal {
                    tx.scroll_into_view_in("vl", format!("o{}", s.active));
                }
                true
            });
        let blank = s.pinned.then_some(s.active);
        let rows = col()
            .key("stack")
            .growth(GrowthSpec::default())
            .virtual_rows(
                ROWS,
                ROW,
                |_: &S, i| format!("o{i}").into(),
                move |_: &S, i| {
                    if blank == Some(i) {
                        return el().size(200.0, ROW).a11y_hidden();
                    }
                    el().role("option")
                        .label(format!("Item {i}"))
                        .size(200.0, ROW)
                        .on_press(move |s: &mut S| s.presses.push(i))
                },
            );
        let mut content = col().w_full().instant_changes().child(rows);
        if s.pinned {
            content = content.child(
                el().key("pin")
                    .role("option")
                    .label(format!("Item {}", s.active))
                    .size(200.0, ROW)
                    .absolute(0.0, s.active as f32 * ROW)
                    .position_in_set(s.active + 1, ROWS)
                    .on_press(|s: &mut S| s.presses.push(s.active)),
            );
        }
        let surface = col()
            .key("vl")
            .role("listbox")
            .label("Fruit")
            .preserve_focus_on_press(true)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .size(200.0, 100.0)
            .anchored("cb", Side::Bottom, Align::Start, 2.0)
            .transition(Transition::none())
            .child(content);
        col().w_full().h_full().child(field).child(surface)
    }

    fn runtime(s: S) -> Runtime<S> {
        let mut rt = Runtime::new(s, view, (400.0, 400.0), Env::default());
        for _ in 0..3 {
            rt.frame(FRAME);
        }
        focus(&mut rt, "cb");
        rt
    }

    fn descendant(rt: &Runtime<S>) -> Value {
        node(rt, "cb")["activeDescendant"].clone()
    }

    fn options_named(rt: &Runtime<S>, name: &str) -> Vec<Value> {
        let tree = rt.accessibility_json();
        let mut options = Vec::new();
        with_role(&tree, "list-box-option", &mut options);
        options
            .into_iter()
            .filter(|o| o["name"] == name)
            .cloned()
            .collect()
    }

    #[test]
    fn an_active_descendant_naming_an_unbuilt_row_is_dropped_from_the_field() {
        let mut rt = runtime(S::default());
        for _ in 0..3 {
            key(&mut rt, Key::Down);
        }
        assert_eq!(descendant(&rt), "o3");
        key(&mut rt, Key::PageDown);
        for _ in 0..10 {
            rt.frame(FRAME);
        }
        assert!(!mounted(&rt, "o103"));
        assert!(descendant(&rt).is_null());
    }

    #[test]
    fn a_reveal_from_the_key_handler_builds_the_row_in_the_keys_own_frame() {
        let mut rt = runtime(S {
            reveal: true,
            ..S::default()
        });
        key(&mut rt, Key::PageDown);
        assert!(mounted(&rt, "o100"));
        assert_eq!(descendant(&rt), "o100");
        assert_eq!(focused(&rt), "cb(ring)", "the reveal moves no focus");
        assert_eq!(node(&rt, "o100")["position"], 101);
        assert_eq!(node(&rt, "stack")["setSize"], 200);
    }

    #[test]
    fn a_pinned_copy_is_the_one_option_read_for_its_row_built_or_not() {
        let mut rt = runtime(S {
            pinned: true,
            ..S::default()
        });
        for _ in 0..2 {
            key(&mut rt, Key::Down);
        }
        assert!(mounted(&rt, "o2"), "the blank row is built");
        assert_eq!(descendant(&rt), "pin");
        let read = options_named(&rt, "Item 2");
        assert_eq!(read.len(), 1, "the hidden blank is not read: {read:?}");
        assert_eq!(read[0]["key"], "pin");
        assert_eq!(read[0]["position"], 3);
        assert_eq!(
            node(&rt, "vl")["setSize"],
            200,
            "the set size an item names lands on its container"
        );

        key(&mut rt, Key::PageDown);
        for _ in 0..10 {
            rt.frame(FRAME);
        }
        assert!(
            !mounted(&rt, "o102"),
            "no reveal ran, so the row is unbuilt"
        );
        assert_eq!(descendant(&rt), "pin", "the reference holds all the same");
        let read = options_named(&rt, "Item 102");
        assert_eq!(read.len(), 1);
        assert_eq!(read[0]["position"], 103);
    }

    #[test]
    fn a_reveal_of_the_blank_row_brings_the_pinned_copy_under_the_pointer() {
        let mut rt = runtime(S {
            pinned: true,
            reveal: true,
            ..S::default()
        });
        key(&mut rt, Key::PageDown);
        for _ in 0..10 {
            rt.frame(FRAME);
        }
        let (list, pin) = (rect(&rt, "vl"), rect(&rt, "pin"));
        assert!(
            pin[1] >= list[1] && pin[1] + pin[3] <= list[1] + list[3] + 0.5,
            "the pinned copy sits where its row is: {pin:?} in {list:?}"
        );
        let at = press_down(&mut rt, "pin");
        press_up(&mut rt, at);
        assert_eq!(
            rt.state.presses,
            [100],
            "a press there reaches the pinned copy"
        );
        assert_eq!(focused(&rt), "cb");
    }
}

mod tab {
    use super::*;
    use rune::{Align, Cx, El, Env, Side, TextEdit, TextStyle, Transition, col, el, text_input};

    #[derive(Default)]
    struct S {
        q: TextEdit,
        open: bool,
        tabs: Vec<bool>,
    }

    fn stop(key: &str) -> El {
        el().key(key)
            .role("button")
            .label(key)
            .focusable(true)
            .size(80.0, 20.0)
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let field = text_input(&s.q, TextStyle::new(14.0, 400.0))
            .single_line()
            .key("cb")
            .label("Fruit")
            .size(200.0, 24.0)
            .on_edit(|s: &mut S| &mut s.q)
            .on_input_key(|s: &mut S, ev: &KeyEvent, _| {
                if ev.key == Key::Tab {
                    s.tabs.push(ev.mods.shift);
                }
                false
            });
        let mut root = col()
            .w_full()
            .h_full()
            .child(stop("before"))
            .child(field)
            .child(stop("after"));
        if s.open {
            let rows = (0..3).map(|i| {
                el().key(format!("o{i}"))
                    .role("option")
                    .label(format!("Item {i}"))
                    .size(200.0, 20.0)
                    .on_press(|_: &mut S| {})
            });
            root = root.child(
                col()
                    .key("lb")
                    .role("listbox")
                    .label("Fruit")
                    .preserve_focus_on_press(true)
                    .anchored("cb", Side::Bottom, Align::Start, 2.0)
                    .transition(Transition::none())
                    .children(rows),
            );
        }
        root
    }

    #[test]
    fn tab_and_shift_tab_reach_the_key_handler_and_pass_an_open_list_of_unfocusable_rows() {
        for open in [false, true] {
            let app = S {
                open,
                ..S::default()
            };
            let mut rt = Runtime::new(app, view, (400.0, 300.0), Env::default());
            rt.set_full_keyboard_access(true);
            rt.frame(0.0);
            focus(&mut rt, "cb");
            key(&mut rt, Key::Tab);
            assert_eq!(focused(&rt), "after(ring)", "open={open}");
            focus(&mut rt, "cb");
            shift(&mut rt, Key::Tab);
            assert_eq!(focused(&rt), "before(ring)", "open={open}");
            assert_eq!(rt.state.tabs, [false, true]);
            assert_eq!(rt.state.open, open, "Rune closes nothing on Tab");
        }
    }
}

mod announce {
    use super::*;
    use rune::{Cx, El, Env, LiveRegion, TextEdit, TextStyle, col, text_input};

    #[derive(Default)]
    struct S {
        q: TextEdit,
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let field = text_input(&s.q, TextStyle::new(14.0, 400.0))
            .single_line()
            .key("cb")
            .label("Fruit")
            .size(200.0, 24.0)
            .on_edit(|s: &mut S| &mut s.q);
        col().w_full().h_full().child(field)
    }

    fn say(rt: &mut Runtime<S>, words: &'static str) {
        rt.update(move |_, tx| tx.announce(words, LiveRegion::Polite));
        rt.frame(FRAME);
    }

    #[test]
    fn announce_names_the_windows_polite_status_node_and_moves_no_focus() {
        let mut rt = Runtime::new(S::default(), view, (400.0, 300.0), Env::default());
        rt.frame(0.0);
        focus(&mut rt, "cb");
        let polite = vec!["live-polite".to_owned()];
        assert_eq!(
            announced(&rt),
            [(String::new(), polite.clone())],
            "silent at first"
        );
        say(&mut rt, "3 results");
        assert_eq!(announced(&rt), [("3 results".to_owned(), polite.clone())]);
        assert_eq!(focused(&rt), "cb(ring)");
        rt.frame(FRAME);
        assert_eq!(
            announced(&rt),
            [("3 results".to_owned(), polite.clone())],
            "the words stay through a frame that says nothing"
        );
        say(&mut rt, "3 results");
        assert_eq!(
            announced(&rt),
            [("3 results\u{200B}".to_owned(), polite.clone())],
            "every other announcement ends in a zero-width space, so the same words said \
             again still change the node: a caller that wants silence stays quiet"
        );
        say(&mut rt, "2 results");
        assert_eq!(announced(&rt), [("2 results".to_owned(), polite)]);
    }

    /// The poll Rune runs again in the key's frame, after its handler, announces into that
    /// frame's tree. Rune `272a23c` ran no second poll: the next frame's poll announced it.
    #[test]
    fn announce_from_the_poll_is_in_that_frames_tree() {
        let mut rt = Runtime::new(S::default(), view, (400.0, 300.0), Env::default());
        rt.frame(0.0);
        rt.poll = Some(|s: &mut S, _, tx| {
            if s.q.text == "a" {
                tx.announce("1 result", LiveRegion::Polite);
            }
            false
        });
        focus(&mut rt, "cb");
        typed(&mut rt, "a");
        assert_eq!(announced(&rt)[0].0, "1 result");
    }
}

mod wrapper {
    use super::*;
    use rune::{Cx, El, Env, TextEdit, TextStyle, col, el, row, text, text_input};

    #[derive(Default)]
    struct S {
        q: TextEdit,
        open: bool,
        field_named: bool,
        pressable: bool,
        preserves_focus: bool,
        presses: Vec<&'static str>,
        changes: usize,
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let mut field = text_input(&s.q, TextStyle::new(14.0, 400.0))
            .single_line()
            .key("cb")
            .size(200.0, 24.0)
            .on_edit(|s: &mut S| &mut s.q)
            .on_input_change(|s: &mut S, _| s.changes += 1)
            .on_press(|s: &mut S| s.presses.push("field"));
        if s.field_named {
            field = field
                .labelled_by("lbl")
                .expanded(s.open)
                .active_descendant("o1");
        }
        let mut frame = row()
            .key("frame")
            .role("combobox")
            .labelled_by("lbl")
            .expanded(s.open)
            .padding(6.0)
            .child(field);
        if s.pressable {
            frame = frame.on_press(|s: &mut S| s.presses.push("frame"));
        }
        if s.preserves_focus {
            frame = frame.preserve_focus_on_press(true);
        }
        let stop = |key: &str| {
            el().key(key)
                .role("button")
                .label(key)
                .focusable(true)
                .size(80.0, 20.0)
        };
        let mut root = col()
            .w_full()
            .h_full()
            .child(text("Favourite fruit").key("lbl"))
            .child(stop("before"))
            .child(frame)
            .child(stop("after"));
        if s.open {
            root = root.child(col().key("lb").role("listbox").labelled_by("lbl").children(
                (0..3).map(|i| {
                    el().key(format!("o{i}"))
                        .role("option")
                        .label(format!("Item {i}"))
                        .size(200.0, 20.0)
                }),
            ));
        }
        root
    }

    fn runtime(s: S) -> Runtime<S> {
        let mut rt = Runtime::new(s, view, (400.0, 300.0), Env::default());
        rt.set_full_keyboard_access(true);
        rt.frame(0.0);
        rt
    }

    #[test]
    fn a_combobox_wrapper_is_a_combo_box_node_that_lends_the_field_nothing() {
        let rt = runtime(S {
            open: true,
            ..S::default()
        });
        let (frame, field) = (node(&rt, "frame"), node(&rt, "cb"));
        assert_eq!(frame["role"], "combo-box");
        assert_eq!(frame["name"], "Favourite fruit");
        assert!(states(&frame).contains(&"expanded"));
        assert_eq!(frame["children"].as_array().unwrap().len(), 1);
        assert!(actions(&frame).is_empty(), "no press handler, no actions");
        assert_eq!(field["role"], "text-input", "the field keeps its own role");
        assert!(
            field.get("name").is_none(),
            "the wrapper's name is not the field's"
        );
        assert!(!states(&field).contains(&"expanded"));
        assert!(field.get("activeDescendant").is_none());
    }

    #[test]
    fn a_field_that_names_itself_carries_its_own_expanded_state_and_active_descendant() {
        let rt = runtime(S {
            open: true,
            field_named: true,
            ..S::default()
        });
        let field = node(&rt, "cb");
        assert_eq!(field["name"], "Favourite fruit");
        assert!(states(&field).contains(&"expanded"));
        assert_eq!(field["activeDescendant"], "o1");
    }

    #[test]
    fn the_wrapper_adds_no_tab_stop_even_when_it_takes_presses() {
        let mut rt = runtime(S {
            pressable: true,
            preserves_focus: true,
            ..S::default()
        });
        focus(&mut rt, "before");
        key(&mut rt, Key::Tab);
        assert_eq!(focused(&rt), "cb(ring)");
        key(&mut rt, Key::Tab);
        assert_eq!(focused(&rt), "after(ring)");
    }

    #[test]
    fn a_pressable_wrapper_offers_expand_and_collapse_which_run_its_press() {
        let mut rt = runtime(S {
            pressable: true,
            ..S::default()
        });
        focus(&mut rt, "cb");
        assert!(actions(&node(&rt, "frame")).contains(&"expand"));
        assert!(rt.accessibility_action("frame", Ak::Expand, None));
        rt.frame(FRAME);
        assert_eq!(rt.state.presses, ["frame"]);
        assert_eq!(focused(&rt), "cb(ring)", "the action moves no focus");
    }

    #[test]
    fn an_assistive_collapse_is_the_same_press_a_pointer_makes_and_runs_only_while_expanded() {
        let mut rt = runtime(S {
            pressable: true,
            ..S::default()
        });
        assert!(
            !rt.accessibility_action("frame", Ak::Collapse, None),
            "a collapsed wrapper takes no collapse"
        );
        rt.update(|s, _| s.open = true);
        rt.frame(FRAME);
        assert!(actions(&node(&rt, "frame")).contains(&"collapse"));
        assert!(
            !rt.accessibility_action("frame", Ak::Expand, None),
            "an expanded wrapper takes no expand"
        );
        assert!(rt.accessibility_action("frame", Ak::Collapse, None));
        rt.frame(FRAME);
        assert_eq!(rt.state.presses, ["frame"]);

        let at = press_down(&mut rt, "frame");
        press_up(&mut rt, at);
        assert_eq!(
            rt.state.presses,
            ["frame", "frame"],
            "a press on the padding runs the one handler the collapse ran"
        );
    }

    #[test]
    fn an_assistive_expand_on_a_field_with_a_press_handler_runs_it() {
        let mut rt = runtime(S {
            field_named: true,
            ..S::default()
        });
        assert!(actions(&node(&rt, "cb")).contains(&"expand"));
        assert!(rt.accessibility_action("cb", Ak::Expand, None));
        rt.frame(FRAME);
        assert_eq!(
            rt.state.presses,
            ["field"],
            "the handler no pointer press on the text reaches"
        );
    }

    #[test]
    fn a_press_on_the_fields_text_reaches_no_press_handler_and_moves_the_caret() {
        let mut rt = runtime(S {
            pressable: true,
            ..S::default()
        });
        focus(&mut rt, "cb");
        typed(&mut rt, "apple");
        let at = press_down(&mut rt, "cb");
        press_up(&mut rt, at);
        assert!(rt.state.presses.is_empty(), "{:?}", rt.state.presses);
        assert_eq!(rt.state.q.range(), (0, 0));
        assert_eq!(focused(&rt), "cb", "focus stays and the ring drops");
    }

    #[test]
    fn a_press_on_the_wrappers_padding_blurs_the_field_unless_the_wrapper_preserves_focus() {
        for (preserves_focus, during) in [(false, ""), (true, "cb")] {
            let mut rt = runtime(S {
                pressable: true,
                preserves_focus,
                ..S::default()
            });
            focus(&mut rt, "cb");
            let at = press_down(&mut rt, "frame");
            assert_eq!(focused(&rt), during, "preserves_focus={preserves_focus}");
            press_up(&mut rt, at);
            assert_eq!(rt.state.presses, ["frame"]);
            assert_eq!(focused(&rt), during);
        }
    }

    #[test]
    fn a_press_under_a_focusable_ancestor_with_a_key_handler_keeps_focus_either_way() {
        struct InADialog {
            q: TextEdit,
            keeps_selection: bool,
            presses: usize,
        }
        fn view(s: &InADialog, _: &mut Cx<InADialog>) -> El {
            let field = text_input(&s.q, TextStyle::new(14.0, 400.0))
                .single_line()
                .key("cb")
                .label("Fruit")
                .size(200.0, 24.0)
                .on_edit(|s: &mut InADialog| &mut s.q);
            let clear = el()
                .key("clear")
                .size(20.0, 24.0)
                .on_press(|s: &mut InADialog| s.presses += 1);
            let clear = match s.keeps_selection {
                true => clear.keeps_text_selection(),
                false => clear.preserve_focus_on_press(true),
            };
            col()
                .key("surface")
                .focusable(true)
                .tab_index(-1)
                .on_key(|_: &mut InADialog, _: &KeyEvent, _| false)
                .size(300.0, 200.0)
                .child(row().child(field).child(clear))
        }
        for (keeps_selection, during) in [(false, "cb"), (true, "cb")] {
            let app = InADialog {
                q: TextEdit::default(),
                keeps_selection,
                presses: 0,
            };
            let mut rt = Runtime::new(app, view, (400.0, 300.0), Env::default());
            rt.frame(0.0);
            focus(&mut rt, "cb");
            let at = press_down(&mut rt, "clear");
            assert_eq!(focused(&rt), during, "keeps_selection={keeps_selection}");
            press_up(&mut rt, at);
            assert_eq!(rt.state.presses, 1);
            assert_eq!(focused(&rt), during);
        }
    }

    /// Since anomalyco/rune#534, a text field takes the `combobox` role. With a press handler
    /// it offers Expand or Collapse by its `expanded` state and runs that handler for them, and
    /// a pointer's press on its text still goes to the editor alone.
    #[test]
    fn a_field_with_the_combobox_role_takes_expand_and_collapse_through_its_press() {
        struct Field {
            q: TextEdit,
            open: bool,
            presses: usize,
        }
        fn view(s: &Field, _: &mut Cx<Field>) -> El {
            text_input(&s.q, TextStyle::new(14.0, 400.0))
                .single_line()
                .key("cb")
                .role("combobox")
                .label("Fruit")
                .size(200.0, 24.0)
                .expanded(s.open)
                .on_edit(|s: &mut Field| &mut s.q)
                .on_press(|s: &mut Field| {
                    s.presses += 1;
                    s.open = !s.open;
                })
        }
        let app = Field {
            q: TextEdit::default(),
            open: false,
            presses: 0,
        };
        let mut rt = Runtime::new(app, view, (400.0, 300.0), Env::default());
        rt.frame(0.0);
        let field = node(&rt, "cb");
        assert_eq!(field["role"], "editable-combo-box");
        assert!(actions(&field).contains(&"expand"), "{field}");
        assert!(rt.accessibility_action("cb", Ak::Expand, None));
        rt.frame(FRAME);
        assert_eq!((rt.state.presses, rt.state.open), (1, true));
        assert!(actions(&node(&rt, "cb")).contains(&"collapse"));
        assert!(rt.accessibility_action("cb", Ak::Collapse, None));
        rt.frame(FRAME);
        assert_eq!((rt.state.presses, rt.state.open), (2, false));

        let at = press_down(&mut rt, "cb");
        press_up(&mut rt, at);
        assert_eq!(rt.state.presses, 2, "a press on the text runs no handler");
    }

    #[test]
    fn an_assistive_set_value_goes_through_the_editor_and_fires_change() {
        let mut rt = runtime(S::default());
        focus(&mut rt, "cb");
        let value = ActionData::Value("Cherry".into());
        assert!(rt.accessibility_action("cb", Ak::SetValue, Some(value)));
        rt.frame(FRAME);
        assert_eq!(rt.state.q.text, "Cherry");
        assert_eq!(rt.state.changes, 1);
        assert!(!rt.state.q.is_pristine());
    }
}

/// What tells a pointer's press on the wrapper from an assistive expand or collapse, which
/// Rune runs as the same press (`wrapper`).
mod press_origin {
    use super::*;
    use rune::{Cx, El, Env, TextEdit, TextStyle, TouchPhase, Tx, col, row, text_input};

    #[derive(Default)]
    struct S {
        q: TextEdit,
        open: bool,
        heard: Vec<(&'static str, f64)>,
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let field = text_input(&s.q, TextStyle::new(14.0, 400.0))
            .single_line()
            .key("cb")
            .label("Fruit")
            .size(200.0, 24.0)
            .on_edit(|s: &mut S| &mut s.q);
        let frame = row()
            .key("frame")
            .role("combobox")
            .label("Fruit")
            .expanded(s.open)
            .padding(6.0)
            .child(field)
            .on_pointer_move_local(|s: &mut S, _, tx: &mut Tx| {
                s.heard.push(("move", tx.clock()));
                tx.live_only();
            })
            .on_press(|s: &mut S, tx: &mut Tx| {
                s.heard.push(("press", tx.clock()));
                s.open = !s.open;
            });
        col().w_full().h_full().child(frame)
    }

    fn runtime() -> Runtime<S> {
        let mut rt = Runtime::new(S::default(), view, (400.0, 300.0), Env::default());
        rt.frame(0.0);
        rt
    }

    fn padding(rt: &Runtime<S>) -> (f32, f32) {
        let r = rect(rt, "frame");
        (r[0] + 2.0, r[1] + 2.0)
    }

    fn heard_since(rt: &mut Runtime<S>) -> Vec<(&'static str, f64)> {
        std::mem::take(&mut rt.state.heard)
    }

    #[test]
    fn a_pointer_press_on_the_padding_runs_the_wrappers_pointer_move_first_in_its_frame() {
        let mut rt = runtime();
        let (x, y) = padding(&rt);
        rt.pointer_move(x, y);
        rt.frame(FRAME);
        heard_since(&mut rt);

        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(FRAME);
        let heard = heard_since(&mut rt);
        assert_eq!(heard.len(), 2, "{heard:?}");
        assert_eq!(heard[0], ("move", heard[1].1), "{heard:?}");
        assert_eq!(heard[1].0, "press");

        rt.pointer_down(x, y);
        rt.frame(FRAME);
        assert!(heard_since(&mut rt).is_empty(), "the press goes down");
        rt.pointer_up(x, y);
        rt.frame(FRAME);
        let heard = heard_since(&mut rt);
        assert_eq!(
            heard,
            [("move", heard[1].1), ("press", heard[1].1)],
            "a release in a later frame than its press"
        );
    }

    /// A tap runs the press alone, as assistive technology's does, so no pointer move tells
    /// the two apart. Rune `272a23c` ran the wrapper's pointer move first, as for a mouse; Rune
    /// `604b9023f` sends a touch tap no hover move.
    #[test]
    fn a_tap_on_the_padding_runs_the_press_with_no_pointer_move_in_its_frame() {
        let mut rt = runtime();
        let (x, y) = padding(&rt);
        rt.touch(1, TouchPhase::Started, x, y, 0.0);
        rt.frame(FRAME);
        heard_since(&mut rt);
        rt.touch(1, TouchPhase::Ended, x, y, 0.05);
        rt.frame(FRAME);
        let heard = heard_since(&mut rt);
        assert_eq!(heard.len(), 1, "{heard:?}");
        assert_eq!(heard[0].0, "press");
    }

    #[test]
    fn an_assistive_expand_or_collapse_runs_the_press_with_no_pointer_move_in_its_frame() {
        for resting_over_the_wrapper in [false, true] {
            let mut rt = runtime();
            let mut rested_at = None;
            if resting_over_the_wrapper {
                let (x, y) = padding(&rt);
                rt.pointer_move(x, y);
                rt.frame(FRAME);
                let heard = heard_since(&mut rt);
                assert_eq!(heard.len(), 1, "the pointer came to rest: {heard:?}");
                rested_at = Some(heard[0].1);
            }
            for (action, opens) in [(Ak::Expand, true), (Ak::Collapse, false)] {
                assert!(rt.accessibility_action("frame", action, None));
                rt.frame(FRAME);
                let heard = heard_since(&mut rt);
                assert_eq!(
                    heard.iter().map(|&(what, _)| what).collect::<Vec<_>>(),
                    ["press"],
                    "{action:?}, resting={resting_over_the_wrapper}"
                );
                assert_ne!(Some(heard[0].1), rested_at, "a later frame, a later clock");
                assert_eq!(rt.state.open, opens);
                for _ in 0..3 {
                    rt.frame(FRAME);
                }
                assert!(
                    heard_since(&mut rt).is_empty(),
                    "the list opening or closing under a still pointer moves nothing"
                );
            }
        }
    }
}

mod ime {
    use super::*;
    use rune::{Cx, El, Env, Ime, TextEdit, TextStyle, col, el, text_input};

    #[derive(Default)]
    struct S {
        q: TextEdit,
        changes: Vec<(String, Option<String>)>,
        composing_at_key: Vec<bool>,
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let field = text_input(&s.q, TextStyle::new(14.0, 400.0))
            .single_line()
            .key("cb")
            .label("Fruit")
            .size(200.0, 24.0)
            .on_edit(|s: &mut S| &mut s.q)
            .on_input_change(|s: &mut S, tx| {
                let at = tx.focused().map(str::to_owned);
                s.changes.push((s.q.text.clone(), at));
            })
            .on_input_key(|s: &mut S, _: &KeyEvent, _| {
                s.composing_at_key.push(s.q.is_composing());
                false
            });
        let after = el()
            .key("after")
            .role("button")
            .label("After")
            .focusable(true)
            .size(80.0, 20.0);
        col().w_full().h_full().child(field).child(after)
    }

    fn runtime() -> Runtime<S> {
        let mut rt = Runtime::new(S::default(), view, (400.0, 300.0), Env::default());
        rt.frame(0.0);
        focus(&mut rt, "cb");
        rt
    }

    fn ime(rt: &mut Runtime<S>, ev: Ime) {
        rt.ime(ev);
        rt.frame(FRAME);
    }

    fn preedit(text: &str) -> Ime {
        Ime::Preedit(text.into(), None, Vec::new())
    }

    #[test]
    fn a_preedit_fires_no_change_and_the_key_handler_reads_the_composition_as_it_stands() {
        let mut rt = runtime();
        key(&mut rt, Key::Down);
        ime(&mut rt, preedit("か"));
        assert!(rt.state.changes.is_empty());
        assert!(rt.state.q.is_composing());
        assert_eq!(rt.state.q.text, "", "the preedit is not text yet");
        key(&mut rt, Key::Down);
        assert_eq!(rt.state.composing_at_key, [false, true]);
    }

    #[test]
    fn a_commit_fires_change_and_an_emptied_preedit_does_not() {
        let mut rt = runtime();
        ime(&mut rt, preedit("か"));
        ime(&mut rt, Ime::Commit("か".into()));
        assert_eq!(rt.state.q.text, "か");
        assert_eq!(rt.state.changes.len(), 1);
        assert!(!rt.state.q.is_composing());
        ime(&mut rt, preedit("き"));
        ime(&mut rt, preedit(""));
        assert_eq!(rt.state.changes.len(), 1);
        assert!(!rt.state.q.is_composing());
    }

    #[test]
    fn focus_leaving_a_composing_field_commits_the_preedit_in_a_change_that_names_the_field() {
        let mut rt = runtime();
        ime(&mut rt, preedit("さ"));
        focus(&mut rt, "after");
        assert_eq!(rt.state.q.text, "さ");
        assert_eq!(rt.state.changes, [("さ".to_owned(), Some("cb".to_owned()))]);
        assert_eq!(focused(&rt), "after(ring)");
    }

    #[test]
    fn a_window_going_inactive_mid_composition_commits_it_and_the_field_keeps_focus() {
        let mut rt = runtime();
        ime(&mut rt, preedit("さ"));
        rt.finish_composition();
        rt.window_focus(false);
        rt.frame(FRAME);
        assert_eq!(rt.state.q.text, "さ");
        assert_eq!(rt.state.changes.len(), 1);
        assert_eq!(
            focused(&rt),
            "cb(ring)",
            "the element stays focused in a blurred window"
        );
    }

    #[test]
    fn replace_text_cancels_a_composition() {
        let mut rt = runtime();
        ime(&mut rt, preedit("さ"));
        rt.update(|s, _| s.q.replace_text("Apple"));
        rt.frame(FRAME);
        assert_eq!(rt.state.q.text, "Apple");
        assert!(!rt.state.q.is_composing());
        assert!(rt.state.changes.is_empty());
    }
}

mod clear {
    use super::*;
    use rune::{Cx, El, Env, TextEdit, TextStyle, Tx, el, row, text_input};

    #[derive(Default)]
    struct S {
        q: TextEdit,
        changes: usize,
        focused_at_press: Option<String>,
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let field = text_input(&s.q, TextStyle::new(14.0, 400.0))
            .single_line()
            .key("cb")
            .label("Fruit")
            .size(200.0, 24.0)
            .on_edit(|s: &mut S| &mut s.q)
            .on_input_change(|s: &mut S, _| s.changes += 1);
        let clear = el()
            .key("clear")
            .role("button")
            .label("Clear")
            .size(20.0, 24.0)
            .preserve_focus_on_press(true)
            .on_press(|s: &mut S, tx: &mut Tx| {
                s.focused_at_press = tx.focused().map(str::to_owned);
                s.q.clear();
            });
        row().child(field).child(clear)
    }

    #[test]
    fn a_clear_button_that_preserves_focus_empties_the_field_with_no_change_or_blur() {
        let mut rt = Runtime::new(S::default(), view, (400.0, 300.0), Env::default());
        rt.set_full_keyboard_access(true);
        rt.frame(0.0);
        focus(&mut rt, "cb");
        typed(&mut rt, "apple");
        let at = press_down(&mut rt, "clear");
        assert_eq!(focused(&rt), "cb");
        press_up(&mut rt, at);
        assert_eq!(rt.state.q.text, "");
        assert_eq!(rt.state.q.range(), (0, 0));
        assert_eq!(rt.state.focused_at_press.as_deref(), Some("cb"));
        assert_eq!(
            rt.state.changes, 5,
            "only the five typed characters changed it"
        );
        typed(&mut rt, "b");
        assert_eq!(rt.state.q.text, "b");
        key(&mut rt, Key::Tab);
        assert_ne!(focused(&rt), "clear(ring)", "the button is no Tab stop");
    }
}

mod settlement {
    use super::*;
    use rune::{Cx, El, Env, Ime, LiveRegion, TextEdit, TextStyle, Tx, col, el, text_input};
    use rune_ui_behaviors::{Layer, Window, window};
    use ui_behaviors::Overlays;
    use ui_behaviors::overlay::{PopupId, Within};
    use ui_behaviors::popup::{CloseReason, Input, Opener, PopupKind, PopupPolicy, Session};

    const ID: PopupId = PopupId("cb");

    struct App {
        overlays: Overlays,
        q: TextEdit,
        value: &'static str,
        receipt: bool,
        turn: Option<Session>,
        window_active: bool,
        field_shown: bool,
        opens: usize,
        settled: usize,
    }

    const WINDOW: Window<App> = window!(App => overlays);

    fn policy() -> PopupPolicy {
        PopupPolicy::preset(PopupKind::Combobox)
    }

    fn combobox_poll(s: &mut App, now: f64, tx: &mut Tx) -> bool {
        let mut popup = s.overlays.popup(ID, policy());
        let active = tx.focused() == Some("cb") && s.window_active;
        let edited = std::mem::take(&mut s.receipt);
        if edited && !popup.is_open() && active {
            let _ = popup.apply(Input::Open(Opener::Programmatic));
            s.turn = Some(popup.session());
            s.opens += 1;
            tx.announce("1 result", LiveRegion::Polite);
        } else if popup.is_open() && !active {
            let _ = popup.apply(Input::Close(CloseReason::FocusOut));
        }
        let session = popup.session();
        let _ = s.overlays.commit(ID, Within::PAGE, popup, now);
        let ended = s.turn.is_some_and(|turn| turn != session);
        if ended || (edited && s.turn.is_none()) {
            s.turn = None;
            s.q.replace_text(s.value);
            s.settled += 1;
        }
        edited || ended
    }

    fn view(s: &App, _: &mut Cx<App>) -> El {
        let layer = Layer::new(WINDOW, s)
            .on_window_focus(|s: &mut App, focused, _| s.window_active = focused);
        let field = text_input(&s.q, TextStyle::new(14.0, 400.0))
            .single_line()
            .key("cb")
            .label("Fruit")
            .size(200.0, 24.0)
            .on_edit(|s: &mut App| &mut s.q)
            .on_input_change(|s: &mut App, tx: &mut Tx| {
                s.receipt = true;
                tx.wake_at(tx.clock());
            });
        let after = el()
            .key("after")
            .role("button")
            .label("After")
            .focusable(true)
            .size(80.0, 24.0);
        let page = match s.field_shown {
            true => col().child(field).child(after),
            false => col().child(after),
        };
        layer.mount(page).expect("mounts")
    }

    fn runtime() -> Runtime<App> {
        let app = App {
            overlays: Overlays::new(),
            q: TextEdit::new("Apple"),
            value: "Apple",
            receipt: false,
            turn: None,
            window_active: true,
            field_shown: true,
            opens: 0,
            settled: 0,
        };
        let mut rt = Runtime::new(app, view, (400.0, 300.0), Env::default());
        rt.poll = Some(|s, now, tx| WINDOW.poll_with(s, now, tx, &[&combobox_poll]));
        rt.frame(0.0);
        focus(&mut rt, "cb");
        rt
    }

    fn open_by_typing(rt: &mut Runtime<App>) {
        rt.key(KeyEvent {
            key: Key::Text("x".into()),
            mods: Mods::default(),
        });
        rt.frame(FRAME);
        assert_eq!(rt.state.q.text, "Applex");
        assert!(
            !rt.state.overlays.is_open(ID),
            "the change only left a receipt"
        );
        assert!(rt.wake_deadline().is_some(), "and asked for a frame");
        rt.frame(FRAME);
        assert!(
            rt.state.overlays.is_open(ID),
            "the next poll opened the list"
        );
        rt.frame(FRAME);
    }

    fn frames_until_settled(rt: &mut Runtime<App>) -> usize {
        let mut frames = 0;
        while rt.state.settled == 0 && frames < 6 {
            rt.frame(FRAME);
            frames += 1;
        }
        frames
    }

    #[test]
    fn a_press_elsewhere_closes_and_reverts_in_the_poll_after_the_press() {
        let mut rt = runtime();
        open_by_typing(&mut rt);
        let r = rect(&rt, "after");
        rt.pointer_down(r[0] + 4.0, r[1] + 4.0);
        rt.pointer_up(r[0] + 4.0, r[1] + 4.0);
        let frames = frames_until_settled(&mut rt);
        assert_eq!(
            frames, 2,
            "the press's frame, then the poll that sees focus gone"
        );
        assert!(!rt.state.overlays.is_open(ID));
        assert_eq!(rt.state.q.text, "Apple");
        assert!(rt.state.q.is_pristine(), "the revert is the app's write");
        for _ in 0..4 {
            rt.frame(FRAME);
        }
        assert_eq!(rt.state.settled, 1, "it settles once");
        assert_eq!(rt.state.opens, 1);
    }

    #[test]
    fn window_blur_closes_and_the_next_poll_reverts() {
        let mut rt = runtime();
        open_by_typing(&mut rt);
        rt.window_focus(false);
        let frames = frames_until_settled(&mut rt);
        // Rune commits the blur's handler at the key loss the blur queues, then polls again.
        assert_eq!(frames, 1, "the poll after the blur, in its frame");
        assert!(!rt.state.overlays.is_open(ID));
        assert_eq!(rt.state.q.text, "Apple");
        assert_eq!(
            focused(&rt),
            "cb(ring)",
            "the field is still the focused element"
        );
        for _ in 0..4 {
            rt.frame(FRAME);
        }
        assert_eq!(
            (rt.state.settled, rt.state.opens),
            (1, 1),
            "and nothing reopens"
        );
    }

    #[test]
    fn a_composition_finished_by_a_blur_never_opens_the_list_or_announces() {
        let mut rt = runtime();
        rt.ime(Ime::Preedit("さ".into(), None, Vec::new()));
        rt.frame(FRAME);
        assert!(!rt.state.receipt, "a preedit fires no change");
        rt.update(|_, tx| tx.focus("after", true));
        rt.frame(FRAME);
        assert_eq!(rt.state.q.text, "Appleさ", "the blur committed the preedit");
        assert!(rt.state.receipt, "in a change, which left a receipt");
        assert!(!rt.state.overlays.is_open(ID));
        let frames = frames_until_settled(&mut rt);
        assert_eq!(
            frames, 1,
            "the next poll finds the field unfocused and settles"
        );
        assert_eq!(rt.state.q.text, "Apple");
        for _ in 0..4 {
            rt.frame(FRAME);
        }
        assert_eq!(rt.state.opens, 0, "no transient open");
        assert_eq!(announced(&rt)[0].0, "", "and nothing was said");
    }

    #[test]
    fn a_composition_finished_by_window_blur_never_opens_the_list() {
        let mut rt = runtime();
        rt.ime(Ime::Preedit("さ".into(), None, Vec::new()));
        rt.frame(FRAME);
        rt.finish_composition();
        rt.window_focus(false);
        let frames = frames_until_settled(&mut rt);
        assert_eq!(frames, 1, "the poll after the blur, in its frame");
        assert_eq!(rt.state.q.text, "Apple");
        assert_eq!(
            rt.state.opens, 0,
            "the field kept focus but the window is inactive"
        );
    }

    #[test]
    fn the_poll_settles_a_field_the_view_stopped_building() {
        let mut rt = runtime();
        open_by_typing(&mut rt);
        rt.update(|s, tx| {
            let mut popup = s.overlays.popup(ID, policy());
            let _ = popup.apply(Input::Close(CloseReason::ParentClose));
            let _ = s.overlays.commit(ID, Within::PAGE, popup, tx.clock());
            s.field_shown = false;
        });
        let frames = frames_until_settled(&mut rt);
        assert_eq!(frames, 1);
        assert!(!mounted(&rt, "cb"));
        assert_eq!(rt.state.q.text, "Apple");
        assert_eq!(rt.state.settled, 1);
    }
}

/// Rune `272a23c` left busy out of the JSON.
#[test]
fn a_busy_listbox_reads_busy_in_accesskit_and_in_the_json() {
    use rune::{Cx, El, Env, col, text};

    fn view(busy: &bool, _: &mut Cx<bool>) -> El {
        col()
            .key("list")
            .role("listbox")
            .busy(*busy)
            .child(text("Apple"))
    }
    fn busy(rt: &Runtime<bool>) -> Vec<bool> {
        let tree = rt.accessibility_tree();
        let lists = tree
            .nodes
            .iter()
            .filter(|(_, n)| n.author_id() == Some("list"));
        lists.map(|(_, n)| n.is_busy()).collect()
    }
    let mut rt = Runtime::new(true, view, (200.0, 100.0), Env::default());
    rt.frame(0.0);
    assert_eq!(busy(&rt), [true]);
    let list = node(&rt, "list");
    assert!(list.to_string().contains("busy"), "{list}");
    rt.update(|busy, _| *busy = false);
    rt.frame(FRAME);
    assert_eq!(busy(&rt), [false]);
}

/// What Rune does with an Enter a field's key handler passes: a free-text combobox submits
/// through it.
mod submit {
    use super::*;
    use rune::{Cx, El, Env, Ime, TextEdit, TextStyle, col, el, text_input};

    #[derive(Default)]
    struct S {
        q: TextEdit,
        on_submit: bool,
        log: Vec<String>,
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let field = text_input(&s.q, TextStyle::new(14.0, 400.0))
            .single_line()
            .key("cb")
            .label("Search")
            .size(200.0, 24.0)
            .on_edit(|s: &mut S| &mut s.q)
            .on_input_key(|_: &mut S, _: &KeyEvent, _| false);
        let field = match s.on_submit {
            true => field.on_submit(|s: &mut S, _| s.log.push(format!("submit {:?}", s.q.text))),
            false => field,
        };
        let go = el()
            .key("go")
            .role("button")
            .label("Go")
            .size(80.0, 20.0)
            .default_button()
            .on_press(|s: &mut S| s.log.push("default".to_owned()));
        col().w_full().h_full().child(field).child(go)
    }

    fn runtime(on_submit: bool) -> Runtime<S> {
        let s = S {
            on_submit,
            ..S::default()
        };
        let mut rt = Runtime::new(s, view, (400.0, 300.0), Env::default());
        rt.frame(0.0);
        focus(&mut rt, "cb");
        rt
    }

    #[test]
    fn a_passed_enter_runs_on_submit_with_the_text_as_typed_and_presses_no_default_button() {
        let mut rt = runtime(true);
        typed(&mut rt, "ripe berry ");
        key(&mut rt, Key::Enter);
        assert_eq!(rt.state.log, ["submit \"ripe berry \""]);
    }

    #[test]
    fn a_passed_enter_with_no_on_submit_presses_the_default_button() {
        let mut rt = runtime(false);
        typed(&mut rt, "berry");
        key(&mut rt, Key::Enter);
        assert_eq!(rt.state.log, ["default"]);
    }

    #[test]
    fn a_passed_enter_while_composing_submits_nothing() {
        for on_submit in [true, false] {
            let mut rt = runtime(on_submit);
            rt.ime(Ime::Preedit("か".into(), None, Vec::new()));
            rt.frame(FRAME);
            key(&mut rt, Key::Enter);
            assert!(rt.state.log.is_empty(), "{on_submit}: {:?}", rt.state.log);
        }
    }
}
