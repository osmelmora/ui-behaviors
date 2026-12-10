//! The Rune behavior the menubar relies on and no other facts test covers: a `modal` handler set
//! on an element that stays mounted, the bar, while a menu is open. Everything inside the bar,
//! and an overlay anchored to one of its items, stays live; the rest of the page doesn't.

use crate::common;

use common::drive::{FRAME, center, click, focused, has, node, states};
use rune::{Align, Cx, El, Env, Key, KeyEvent, Mods, Runtime, Side, Transition, Tx, col, el, row};

const WINDOW: (f32, f32) = (400.0, 300.0);

#[derive(Default)]
struct App {
    modal: bool,
    menu: bool,
    dismissed: Vec<bool>,
    moves_over_b: usize,
    hovers_b: Vec<bool>,
    pressed: Vec<&'static str>,
}

fn pressable(key: &'static str) -> El {
    el().key(key)
        .role("button")
        .label(key)
        .size(60.0, 24.0)
        .focusable(true)
        .on_press(move |s: &mut App| s.pressed.push(key))
}

fn view(s: &App, _: &mut Cx<App>) -> El {
    let bar = row()
        .key("bar")
        .role("menubar")
        .label("Editor")
        .child(pressable("a"))
        .child(
            pressable("b")
                .on_pointer_move_local(|s: &mut App, _, _: &mut Tx| s.moves_over_b += 1)
                .on_hover_change(|s: &mut App, inside: bool, _: &mut Tx| s.hovers_b.push(inside)),
        );
    let bar = match s.modal {
        true => bar.modal_tx(true, |s: &mut App, tx: &mut Tx| {
            s.dismissed.push(tx.by_keys());
            s.modal = false;
            s.menu = false;
        }),
        false => bar,
    };
    let page = col()
        .child(pressable("before"))
        .child(bar)
        .child(el().size(10.0, 120.0))
        .child(pressable("outside"));
    let menu = s.menu.then(|| {
        col()
            .key("menu")
            .role("menu")
            .label("a")
            .anchored("a", Side::Bottom, Align::Start, 4.0)
            .transition(Transition::none())
            .child(pressable("item"))
    });
    el().w_full().h_full().child(page).children(menu)
}

fn app() -> Runtime<App> {
    let mut rt = Runtime::new(App::default(), view, WINDOW, Env::default());
    rt.frame(0.0);
    rt
}

fn open(rt: &mut Runtime<App>) {
    rt.update(|s, _| {
        s.modal = true;
        s.menu = true;
    });
    rt.frame(FRAME);
    rt.frame(FRAME);
}

#[test]
fn a_bar_that_takes_the_modal_keeps_its_items_and_an_overlay_anchored_to_one_live() {
    let mut rt = app();
    open(&mut rt);
    let (x, y) = center(&rt, "b");
    rt.pointer_move(x, y);
    rt.frame(FRAME);
    rt.pointer_move(x + 2.0, y);
    rt.frame(FRAME);
    assert_eq!(rt.state.moves_over_b, 2, "the pointer's moves over an item");
    assert_eq!(rt.state.hovers_b, [true], "the pointer entering an item");
    click(&mut rt, "b");
    click(&mut rt, "item");
    assert_eq!(rt.state.pressed, ["b", "item"]);
    assert_eq!(rt.state.dismissed, Vec::<bool>::new());
    assert!(rt.state.modal);
}

#[test]
fn a_press_outside_the_bar_and_its_overlay_dismisses_and_reaches_nothing() {
    let mut rt = app();
    open(&mut rt);
    click(&mut rt, "outside");
    assert_eq!(rt.state.dismissed, [false], "dismissed by the pointer");
    assert_eq!(rt.state.pressed, Vec::<&str>::new());
    click(&mut rt, "outside");
    assert_eq!(
        rt.state.pressed,
        ["outside"],
        "with the modal dropped, the next press lands"
    );
}

#[test]
fn escape_that_no_item_takes_dismisses_by_keys() {
    let mut rt = app();
    rt.update(|_, tx| tx.focus("a", true));
    rt.frame(FRAME);
    open(&mut rt);
    assert_eq!(
        focused(&rt),
        "a(ring)",
        "focus stays on the item as the bar turns modal"
    );
    rt.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    rt.frame(FRAME);
    assert_eq!(rt.state.dismissed, [true]);
}

#[test]
fn the_bar_takes_the_modal_again_after_dropping_it() {
    let mut rt = app();
    for round in 1..=2 {
        open(&mut rt);
        click(&mut rt, "b");
        assert!(
            rt.state.modal,
            "round {round}: a press inside the bar keeps it"
        );
        click(&mut rt, "outside");
        assert_eq!(rt.state.dismissed.len(), round, "round {round}");
    }
    assert_eq!(rt.state.pressed, ["b", "b"]);
}

#[test]
fn the_bar_as_modal_leaves_only_itself_and_its_overlay_to_assistive_technology() {
    let mut rt = app();
    assert!(has(&rt, "outside"));
    assert_eq!(node(&rt, "bar")["role"], "menu-bar");
    open(&mut rt);
    for key in ["bar", "a", "b", "menu", "item"] {
        assert!(has(&rt, key), "{key} reads");
    }
    for key in ["before", "outside"] {
        assert!(!has(&rt, key), "{key} is hidden");
    }
    assert!(
        !states(&node(&rt, "bar")).contains(&"modal"),
        "only a dialog reports the modal state"
    );
}
