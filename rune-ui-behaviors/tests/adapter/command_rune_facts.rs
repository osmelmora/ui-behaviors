use rune::{
    El, Env, Key, KeyEvent, Keybind, Mods, Runtime, TextEdit, TextStyle, Tx, col, el, text_input,
};

const FRAME: f64 = 1.0 / 60.0;
const PRIMARY: Mods = Mods {
    shift: false,
    ctrl: false,
    alt: false,
    cmd: true,
    logo: false,
};

struct App {
    open: bool,
    page_field: TextEdit,
    modal_field: TextEdit,
    log: Vec<String>,
}

fn field(key: &str, edit: &TextEdit, which: fn(&mut App) -> &mut TextEdit) -> El {
    let named = key.to_owned();
    text_input(edit, TextStyle::new(14.0, 400.0))
        .single_line()
        .key(key)
        .label(key)
        .w(200.0)
        .on_edit(which)
        .on_input_change(move |s: &mut App, _: &mut Tx| {
            let text = which(s).text.clone();
            s.log.push(format!("{named} changed to {text:?}"));
        })
        .on_input_key(move |s: &mut App, ev: &KeyEvent, _: &mut Tx| {
            let text = which(s).text.clone();
            s.log.push(format!("key {:?} sees {text:?}", ev.key));
            false
        })
}

fn button(key: &str) -> El {
    el().key(key)
        .role("button")
        .label(key)
        .focusable(true)
        .size(80.0, 30.0)
}

fn view(s: &App, _: &mut rune::Cx<App>) -> El {
    let page = col()
        .child(button("before"))
        .child(field("page-field", &s.page_field, |s| &mut s.page_field))
        .child(button("hinted").shortcut_hint("⌘K"));
    let root = el().key("root").w_full().h_full().child(page);
    if !s.open {
        return root;
    }
    let modal = col()
        .key("modal")
        .role("dialog")
        .label("Palette")
        .child(field("modal-field", &s.modal_field, |s| &mut s.modal_field))
        .modal_tx(true, |s: &mut App, _: &mut Tx| s.open = false);
    root.child(modal)
}

fn runtime() -> Runtime<App> {
    let app = App {
        open: false,
        page_field: TextEdit::new(""),
        modal_field: TextEdit::new(""),
        log: Vec::new(),
    };
    let mut rt = Runtime::new(app, view, (400.0, 300.0), Env::default());
    rt.on_key = Some(|s: &mut App, ev: &KeyEvent, tx: &mut Tx| {
        let palette = Keybind::new("mod+k");
        let heard = palette.matches_tx(ev, tx);
        if heard {
            s.log.push(format!("on_key mod+k, open {}", s.open));
            s.open = true;
        }
        heard
    });
    rt.set_full_keyboard_access(true);
    rt.frame(0.0);
    rt
}

fn key(rt: &mut Runtime<App>, key: Key, mods: Mods) {
    rt.key(KeyEvent { key, mods });
    rt.frame(FRAME);
    rt.frame(FRAME);
}

fn focus(rt: &mut Runtime<App>, key: &'static str) {
    rt.update(move |_, tx| tx.focus(key, true));
    rt.frame(FRAME);
    rt.frame(FRAME);
}

fn focused(rt: &Runtime<App>) -> String {
    let elements = rt.elements().into_iter();
    let focused = elements
        .filter(|e| e.focused)
        .map(|e| e.key.unwrap_or_default());
    focused.collect::<Vec<_>>().join(",")
}

#[test]
fn a_primary_letter_in_a_focused_field_types_nothing_and_reaches_the_windows_on_key() {
    let mut rt = runtime();
    focus(&mut rt, "page-field");
    key(&mut rt, Key::Text("k".into()), PRIMARY);
    assert_eq!(rt.state.page_field.text, "");
    assert!(rt.state.open);
    assert_eq!(
        rt.state.log,
        [
            "key Text(\"k\") sees \"\"".to_owned(),
            "on_key mod+k, open false".to_owned()
        ],
        "the field's own handler first, then the window's"
    );
}

/// So a command whose shortcut is an Enter with a modifier is run from the field's own key hook.
#[test]
fn a_focused_field_takes_enter_from_the_windows_on_key_whatever_is_held_with_it() {
    let mut rt = runtime();
    rt.on_key = Some(|s: &mut App, ev: &KeyEvent, _: &mut Tx| {
        s.log.push(format!("on_key {:?}", ev.key));
        false
    });
    let alt = Mods {
        alt: true,
        ..Mods::default()
    };
    for mods in [Mods::default(), PRIMARY, alt] {
        focus(&mut rt, "page-field");
        rt.state.log.clear();
        key(&mut rt, Key::Enter, mods);
        assert_eq!(rt.state.log, ["key Enter sees \"\""], "{mods:?}");
        focus(&mut rt, "before");
        rt.state.log.clear();
        key(&mut rt, Key::Enter, mods);
        assert_eq!(rt.state.log, ["on_key Enter"], "{mods:?} on a button");
    }
}

#[test]
fn the_windows_on_key_runs_while_a_modal_is_open_with_focus_in_its_field() {
    let mut rt = runtime();
    key(&mut rt, Key::Text("k".into()), PRIMARY);
    assert!(rt.state.open);
    focus(&mut rt, "modal-field");
    rt.state.log.clear();
    key(&mut rt, Key::Text("k".into()), PRIMARY);
    assert_eq!(
        rt.state.log.last().map(String::as_str),
        Some("on_key mod+k, open true"),
        "no modal guard keeps it from the window's handler"
    );
}

#[test]
fn a_modal_gives_focus_back_to_what_had_it_when_the_windows_on_key_opened_it() {
    let mut rt = runtime();
    focus(&mut rt, "before");
    key(&mut rt, Key::Text("k".into()), PRIMARY);
    assert!(rt.state.open);
    focus(&mut rt, "modal-field");
    key(&mut rt, Key::Escape, Mods::default());
    assert!(!rt.state.open);
    assert_eq!(focused(&rt), "before");

    focus(&mut rt, "page-field");
    key(&mut rt, Key::Text("k".into()), PRIMARY);
    rt.update(|s, _| s.open = false);
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert_eq!(
        focused(&rt),
        "page-field",
        "a close by the app restores it too"
    );
}

#[test]
fn a_typed_key_changes_the_field_before_the_next_keys_handler_runs() {
    let mut rt = runtime();
    focus(&mut rt, "page-field");
    key(&mut rt, Key::Text("a".into()), Mods::default());
    key(&mut rt, Key::Down, Mods::default());
    assert_eq!(
        rt.state.log,
        [
            "key Text(\"a\") sees \"\"",
            "page-field changed to \"a\"",
            "key Down sees \"a\"",
        ]
    );
}

#[test]
fn a_shortcut_hint_reads_as_the_nodes_shortcut_and_a_keybind_labels_it_per_platform() {
    let rt = runtime();
    let tree = rt.accessibility_json();
    fn find<'a>(v: &'a rune::rune_json::Value, key: &str) -> Option<&'a rune::rune_json::Value> {
        if v["key"] == key {
            return Some(v);
        }
        v["children"].as_array()?.iter().find_map(|c| find(c, key))
    }
    let hinted = find(&tree, "hinted").expect("the hinted button");
    assert_eq!(hinted["shortcut"], "⌘K");
    let label = Keybind::new("mod+k").label();
    match cfg!(target_os = "macos") {
        true => assert_eq!(label, "⌘K"),
        false => assert_eq!(label, "Ctrl+K"),
    }
}
