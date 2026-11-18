mod common;

use behaviors::popup::{CloseReason, Input, Opener};
use behaviors::{Overlays, Select};
use behaviors_rune::{Dialog, Layer, Popover, Select as RuneSelect, Window, lens, window};
use common::drive::*;
use common::{FRUIT, Fruit};
use rune::{
    Cx, El, Env, Key, KeyEvent, Runtime, TextEdit, TextStyle, Transition, Tx, col, el, text,
    text_input,
};

const WINDOW: Window<App> = window!(App => overlays);

#[derive(Clone, Copy, Default, PartialEq)]
enum Content {
    #[default]
    Full,
    Empty,
    RawField,
}

struct App {
    overlays: Overlays,
    fruits: Vec<Fruit>,
    fruit: Select<&'static str>,
    name: TextEdit,
    mail: TextEdit,
    content: Content,
    modal: bool,
    in_dialog: bool,
    outside: usize,
    kept: usize,
}

impl Default for App {
    fn default() -> Self {
        App {
            overlays: Overlays::new(),
            fruits: FRUIT.map(|(name, enabled)| Fruit { name, enabled }).into(),
            fruit: Select::new(Some("Banana")),
            name: TextEdit::default(),
            mail: TextEdit::default(),
            content: Content::Full,
            modal: false,
            in_dialog: false,
            outside: 0,
            kept: 0,
        }
    }
}

fn filters(modal: bool) -> Popover<App> {
    Popover::new("filters", WINDOW)
        .modal(modal)
        .transition(Transition::none())
        .surface(|_| col().size(200.0, 200.0))
}

fn settings() -> Dialog<App> {
    Dialog::new("settings", WINDOW)
        .transition(Transition::none())
        .surface(|_| col().size(240.0, 120.0))
}

fn fruit() -> RuneSelect<App, Vec<Fruit>> {
    RuneSelect::new("fruit", WINDOW, lens!(App => fruits, fruit)).transition(Transition::none())
}

fn field(key: &str, edit: &TextEdit) -> El {
    text_input(edit, TextStyle::new(14.0, 400.0))
        .key(key)
        .size(160.0, 24.0)
        .single_line()
}

fn unkeyed(label: &str) -> El {
    el().role("button")
        .label(label)
        .focusable(true)
        .size(120.0, 24.0)
}

fn filters_content(s: &App, cx: &mut Cx<App>, inner: &mut Layer<App>) -> El {
    match s.content {
        Content::Empty => col(),
        Content::RawField => col()
            .child(button(&inner.key("ripe")))
            .child(field("mail", &s.mail).on_edit(|s: &mut App| &mut s.mail))
            .child(button("apply")),
        Content::Full => col()
            .child(button(&inner.key("ripe")))
            .child(button("apply"))
            .child(inner.field(field("name", &s.name).on_edit(|s: &mut App| &mut s.name)))
            .child(el().key("inner-unkeyed").child(unkeyed("unkeyed inside")))
            .child(fruit().view(s, cx, "Fruit", inner))
            .child(button(&inner.key("last"))),
    }
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let mut layer = Layer::new(WINDOW, s);
    let popover = filters(s.modal);
    let widget = if s.in_dialog {
        settings().view(s, cx, "Settings", &mut layer, |s, cx, inner| {
            col()
                .child(inner.title(text("Settings")))
                .child(button("d-first"))
                .child(popover.view(s, cx, "Filters", inner, filters_content))
                .child(button("d-last"))
        })
    } else {
        popover.view(s, cx, "Filters", &mut layer, filters_content)
    };
    let outside = el()
        .key("outside")
        .role("button")
        .label(s.outside.to_string())
        .focusable(true)
        .size(120.0, 24.0)
        .on_press(|s: &mut App| s.outside += 1);
    let kept = el()
        .key("kept")
        .role("button")
        .label(s.kept.to_string())
        .size(120.0, 24.0)
        .preserve_focus_on_press(true)
        .on_press(|s: &mut App| s.kept += 1);
    let page = col()
        .child(el().key("empty").size(120.0, 24.0))
        .child(outside)
        .child(el().key("page-unkeyed").child(unkeyed("unkeyed outside")))
        .child(kept)
        .child(button("before"))
        .child(widget)
        .child(button("after"));
    layer
        .mount(page)
        .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
}

fn app_key(s: &mut App, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if WINDOW.on_key(s, ev, tx) {
        return true;
    }
    let shortcut = ev.key == Key::Text("j".into());
    if shortcut {
        tx.focus("after", true);
    }
    shortcut
}

fn runtime(app: App) -> Runtime<App> {
    let mut rt = Runtime::new(app, view, (480.0, 420.0), Env::default());
    rt.poll = Some(|s: &mut App, now, tx| WINDOW.poll(s, now, tx));
    rt.on_key = Some(app_key);
    rt.set_full_keyboard_access(true);
    rt.frame(0.0);
    rt
}

fn with(content: Content) -> Runtime<App> {
    runtime(App {
        content,
        ..App::default()
    })
}

fn opened(content: Content) -> Runtime<App> {
    let mut rt = with(content);
    open_by_keyboard(&mut rt);
    rt
}

fn open_by_keyboard(rt: &mut Runtime<App>) {
    focus(rt, "filters");
    plain(rt, Key::Enter);
    settle(rt);
    assert!(mounted(rt, "filters-popup"));
}

fn open(rt: &Runtime<App>) -> bool {
    mounted(rt, "filters-popup")
}

#[test]
fn a_press_on_the_trigger_toggles_it_and_the_trigger_says_so() {
    let mut rt = with(Content::Full);
    assert!(states(&node(&rt, "filters")).contains(&"collapsed"));
    click(&mut rt, "filters");
    settle(&mut rt);
    assert!(open(&rt));
    assert!(states(&node(&rt, "filters")).contains(&"expanded"));

    click(&mut rt, "filters");
    assert!(!open(&rt));
    assert!(states(&node(&rt, "filters")).contains(&"collapsed"));
    assert_eq!(focused(&rt), "filters");
}

#[test]
fn it_is_a_dialog_named_by_its_trigger_that_leaves_the_page_in_the_tree() {
    let rt = opened(Content::Full);
    let popover = node(&rt, "filters-popup");
    assert_eq!(popover["role"], "dialog");
    assert_eq!(popover["name"], "Filters");
    assert!(!states(&popover).contains(&"modal"), "{popover:#}");
    assert!(has(&rt, "before"));
    assert!(!has(&rt, "filters-start") && !has(&rt, "filters-end"));
}

#[test]
fn focus_opens_on_the_first_stop_and_shows_the_ring_only_after_a_keyboard_open() {
    let mut rt = opened(Content::Full);
    assert_eq!(focused(&rt), "filters/ripe(ring)");
    plain(&mut rt, Key::Escape);

    click(&mut rt, "filters");
    settle(&mut rt);
    assert_eq!(focused(&rt), "filters/ripe");
}

#[test]
fn an_empty_popover_rests_focus_on_itself() {
    let mut rt = opened(Content::Empty);
    assert_eq!(focused(&rt), "filters-popup(ring)");
    plain(&mut rt, Key::Escape);

    click(&mut rt, "filters");
    settle(&mut rt);
    assert_eq!(focused(&rt), "filters-popup");
}

#[test]
fn tab_runs_through_the_popover_then_closes_it_and_moves_past_the_trigger() {
    let mut rt = opened(Content::Full);
    for stop in ["apply(ring)", "name(ring)", "(ring)", "fruit(ring)"] {
        plain(&mut rt, Key::Tab);
        assert_eq!(focused(&rt), stop);
        assert!(open(&rt), "open on {stop}");
    }
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "filters/last(ring)");
    plain(&mut rt, Key::Tab);
    settle(&mut rt);
    assert!(!open(&rt));
    assert_eq!(focused(&rt), "after(ring)");
}

#[test]
fn shift_tab_from_the_first_stop_returns_to_the_trigger_and_tab_enters_again() {
    let mut rt = opened(Content::Full);
    key(&mut rt, Key::Tab, SHIFT);
    settle(&mut rt);
    assert_eq!(focused(&rt), "filters(ring)");
    assert!(open(&rt));

    plain(&mut rt, Key::Tab);
    settle(&mut rt);
    assert_eq!(focused(&rt), "filters/ripe(ring)");
    assert!(open(&rt));
}

#[test]
fn tab_from_the_trigger_of_an_empty_popover_closes_it_and_moves_past_the_trigger() {
    let mut rt = opened(Content::Empty);
    focus(&mut rt, "filters");
    assert!(open(&rt));
    plain(&mut rt, Key::Tab);
    settle(&mut rt);
    assert!(!open(&rt));
    assert_eq!(focused(&rt), "after(ring)");
}

#[test]
fn escape_inside_closes_it_and_returns_focus_to_the_trigger() {
    let mut rt = opened(Content::Full);
    plain(&mut rt, Key::Tab);
    plain(&mut rt, Key::Escape);
    assert!(!open(&rt));
    assert_eq!(focused(&rt), "filters(ring)");

    click(&mut rt, "filters");
    settle(&mut rt);
    plain(&mut rt, Key::Escape);
    assert_eq!(focused(&rt), "filters", "a press opened it: no ring");
}

#[test]
fn escape_in_a_wrapped_field_closes_it_and_typing_there_keeps_it_open() {
    let mut rt = opened(Content::Full);
    plain(&mut rt, Key::Tab);
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "name(ring)");
    typed(&mut rt, "ripe");
    assert!(open(&rt));
    assert_eq!(rt.state.name.text, "ripe");

    plain(&mut rt, Key::Escape);
    assert!(!open(&rt));
    assert_eq!(focused(&rt), "filters(ring)");
}

#[test]
fn a_press_outside_goes_through_and_closes_it_on_the_next_frame() {
    let mut rt = opened(Content::Full);
    let (x, y) = center(&rt, "outside");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(FRAME);
    assert_eq!(node(&rt, "outside")["name"], "1", "the press went through");
    rt.frame(FRAME);
    assert!(!open(&rt));
    assert_eq!(focused(&rt), "outside");
}

#[test]
fn a_press_on_empty_space_or_an_unkeyed_page_control_closes_it() {
    for target in ["empty", "page-unkeyed"] {
        let mut rt = opened(Content::Full);
        click(&mut rt, target);
        assert!(!open(&rt), "{target}");
    }
}

#[test]
fn a_press_on_anything_inside_keeps_it_open() {
    let mut rt = opened(Content::Full);
    for target in ["filters/last", "apply", "name", "inner-unkeyed", "apply"] {
        click(&mut rt, target);
        settle(&mut rt);
        assert!(open(&rt), "{target}");
    }
    click(&mut rt, "filters-popup");
    settle(&mut rt);
    assert!(open(&rt), "its own box");
}

#[test]
fn keyboard_focus_moving_inside_after_a_press_keeps_it_open() {
    let mut rt = opened(Content::Full);
    click(&mut rt, "apply");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "name(ring)");
    key(&mut rt, Key::Tab, SHIFT);
    assert_eq!(focused(&rt), "apply(ring)");
    assert!(open(&rt));
}

#[test]
fn a_press_that_moves_no_focus_is_not_seen() {
    let mut rt = opened(Content::Full);
    click(&mut rt, "kept");
    settle(&mut rt);
    assert_eq!(node(&rt, "kept")["name"], "1");
    assert!(open(&rt), "the documented miss");
}

#[test]
fn focus_leaving_by_keyboard_closes_it_while_the_pointer_rests_inside() {
    let mut rt = opened(Content::Full);
    hover(&mut rt, "apply");
    key(&mut rt, Key::Tab, SHIFT);
    settle(&mut rt);
    assert_eq!(focused(&rt), "filters(ring)");
    key(&mut rt, Key::Tab, SHIFT);
    settle(&mut rt);
    assert_eq!(focused(&rt), "before(ring)");
    assert!(!open(&rt));
}

#[test]
fn an_app_shortcut_that_moves_focus_out_keeps_it_open_until_focus_moves_again() {
    let mut rt = opened(Content::Full);
    typed(&mut rt, "j");
    settle(&mut rt);
    assert_eq!(focused(&rt), "after(ring)");
    assert!(open(&rt), "the documented miss");

    focus(&mut rt, "before");
    assert!(!open(&rt));
}

#[test]
fn escape_with_focus_elsewhere_on_the_page_closes_it_and_leaves_focus() {
    let mut rt = opened(Content::Full);
    typed(&mut rt, "j");
    settle(&mut rt);
    assert!(open(&rt));
    plain(&mut rt, Key::Escape);
    assert!(!open(&rt));
    assert_eq!(focused(&rt), "after(ring)");
}

#[test]
fn window_blur_leaves_it_open() {
    let mut rt = opened(Content::Full);
    rt.window_focus(true);
    rt.frame(FRAME);
    rt.window_focus(false);
    settle(&mut rt);
    assert!(open(&rt));
}

#[test]
fn a_select_inside_it_keeps_it_open_while_its_list_has_focus() {
    let mut rt = opened(Content::Full);
    focus(&mut rt, "fruit");
    plain(&mut rt, Key::Down);
    settle(&mut rt);
    assert_eq!(focused(&rt), "fruit/row/Banana(ring)");
    assert!(open(&rt));

    plain(&mut rt, Key::Down);
    plain(&mut rt, Key::Enter);
    settle(&mut rt);
    assert!(!mounted(&rt, "fruit-popup"));
    assert_eq!(focused(&rt), "fruit(ring)");
    assert!(open(&rt));
}

#[test]
fn tab_from_a_raw_field_onto_an_app_keyed_control_reads_as_focus_leaving() {
    let mut rt = opened(Content::RawField);
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "mail(ring)");
    assert!(open(&rt));
    plain(&mut rt, Key::Tab);
    settle(&mut rt);
    assert!(
        !open(&rt),
        "the documented miss: wrap fields with Layer::field"
    );
}

#[test]
fn escape_in_a_raw_field_blurs_it_and_the_popover_closes_without_returning_focus() {
    let mut rt = opened(Content::RawField);
    plain(&mut rt, Key::Tab);
    plain(&mut rt, Key::Escape);
    settle(&mut rt);
    assert!(!open(&rt));
    assert_ne!(
        focused(&rt),
        "filters(ring)",
        "the documented miss: wrap fields with Layer::field"
    );
}

#[test]
fn dispatch_opens_and_closes_it() {
    let mut rt = with(Content::Full);
    focus(&mut rt, "before");
    rt.update(|s, tx| filters(false).dispatch(s, Input::Open(Opener::Programmatic), tx));
    settle(&mut rt);
    settle(&mut rt);
    assert!(open(&rt));
    assert_eq!(focused(&rt), "filters/ripe");

    rt.update(|s, tx| filters(false).dispatch(s, Input::Close(CloseReason::Programmatic), tx));
    settle(&mut rt);
    assert!(!open(&rt));
    assert_eq!(focused(&rt), "filters");
}

fn modal() -> Runtime<App> {
    let mut rt = runtime(App {
        modal: true,
        ..App::default()
    });
    open_by_keyboard(&mut rt);
    rt
}

#[test]
fn a_modal_popover_traps_tab_and_hides_the_page() {
    let mut rt = modal();
    assert!(states(&node(&rt, "filters-popup")).contains(&"modal"));
    assert!(!has(&rt, "before"));
    assert_eq!(focused(&rt), "filters/ripe(ring)");
    key(&mut rt, Key::Tab, SHIFT);
    assert_eq!(focused(&rt), "filters/last(ring)");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "filters/ripe(ring)");
}

#[test]
fn an_outside_press_closes_a_modal_popover_and_reaches_nothing() {
    let mut rt = modal();
    click(&mut rt, "outside");
    assert!(!open(&rt));
    assert_eq!(node(&rt, "outside")["name"], "0");
    assert_eq!(focused(&rt), "filters");
}

#[test]
fn escape_closes_a_modal_popover_and_returns_focus_to_the_trigger() {
    let mut rt = modal();
    plain(&mut rt, Key::Escape);
    assert!(!open(&rt));
    assert_eq!(focused(&rt), "filters(ring)");
}

fn in_dialog() -> Runtime<App> {
    let mut rt = runtime(App {
        in_dialog: true,
        ..App::default()
    });
    focus(&mut rt, "settings");
    plain(&mut rt, Key::Enter);
    assert_eq!(focused(&rt), "d-first(ring)");
    open_by_keyboard(&mut rt);
    rt
}

#[test]
fn a_popover_inside_a_dialog_sits_under_its_trigger_and_takes_the_first_escape() {
    let mut rt = in_dialog();
    assert_eq!(focused(&rt), "filters/ripe(ring)");
    let (trigger, popover) = (rect(&rt, "filters"), rect(&rt, "filters-popup"));
    assert_eq!(popover[0], trigger[0]);
    assert_eq!(popover[1], trigger[1] + trigger[3] + 4.0);
    assert!(has(&rt, "filters-popup") && has(&rt, "settings-popup"));

    plain(&mut rt, Key::Escape);
    assert!(!open(&rt) && has(&rt, "settings-popup"));
    assert_eq!(focused(&rt), "filters(ring)");
    plain(&mut rt, Key::Escape);
    assert!(!has(&rt, "settings-popup"));
    assert_eq!(focused(&rt), "settings(ring)");
}

#[test]
fn tab_out_of_a_popover_inside_a_dialog_moves_on_inside_the_dialog() {
    let mut rt = in_dialog();
    for _ in 0..6 {
        plain(&mut rt, Key::Tab);
    }
    settle(&mut rt);
    assert!(!open(&rt) && has(&rt, "settings-popup"));
    assert_eq!(focused(&rt), "d-last(ring)");
}

#[test]
fn a_press_on_the_dialog_closes_the_popover_inside_it_and_goes_through() {
    let mut rt = in_dialog();
    click(&mut rt, "d-first");
    settle(&mut rt);
    assert!(!open(&rt) && has(&rt, "settings-popup"));
    assert_eq!(focused(&rt), "d-first");
}

#[test]
fn closing_the_dialog_closes_the_popover_open_inside_it() {
    let mut rt = in_dialog();
    rt.update(|s, tx| settings().dispatch(s, Input::Close(CloseReason::Programmatic), tx));
    settle(&mut rt);
    assert!(!open(&rt) && !has(&rt, "settings-popup"));

    focus(&mut rt, "settings");
    plain(&mut rt, Key::Enter);
    assert!(has(&rt, "settings-popup") && !open(&rt));
}

mod trigger_moves_between_levels {
    use behaviors::Overlays;
    use behaviors::popup::{CloseReason, Input, Opener};
    use behaviors_rune::{Dialog, Layer, Popover, Window, window};
    use rune::{Cx, El, Env, Key, Runtime, Transition, col, text};

    use crate::common::drive::*;

    const WINDOW: Window<App> = window!(App => overlays);

    struct App {
        overlays: Overlays,
        trigger_in_dialog: bool,
    }

    fn dialog() -> Dialog<App> {
        Dialog::new("dialog", WINDOW)
            .transition(Transition::none())
            .surface(|_| col().size(240.0, 120.0))
    }

    fn popover(s: &App, cx: &mut Cx<App>, layer: &mut Layer<App>) -> El {
        Popover::new("filters", WINDOW)
            .transition(Transition::none())
            .surface(|_| col().size(120.0, 80.0))
            .view(s, cx, "Filters", layer, |_, _, inner| {
                col().child(button(&inner.key("first")))
            })
    }

    fn view(s: &App, cx: &mut Cx<App>) -> El {
        let mut layer = Layer::new(WINDOW, s);
        let dialog = dialog().view(s, cx, "Dialog", &mut layer, |s, cx, inner| {
            let body = col()
                .child(inner.title(text("Dialog")))
                .child(button("dialog-first"));
            if s.trigger_in_dialog {
                body.child(popover(s, cx, inner))
            } else {
                body
            }
        });
        let page = col().child(dialog);
        let page = if s.trigger_in_dialog {
            page
        } else {
            page.child(popover(s, cx, &mut layer))
        };
        layer.mount(page).unwrap()
    }

    #[test]
    fn an_open_popover_whose_trigger_moved_into_a_dialog_closes_with_that_dialog() {
        let app = App {
            overlays: Overlays::new(),
            trigger_in_dialog: false,
        };
        let mut rt = Runtime::new(app, view, (400.0, 300.0), Env::default());
        rt.poll = Some(|s: &mut App, now, tx| WINDOW.poll(s, now, tx));
        rt.set_full_keyboard_access(true);
        rt.frame(0.0);
        focus(&mut rt, "filters");
        plain(&mut rt, Key::Enter);
        settle(&mut rt);
        assert!(mounted(&rt, "filters-popup"));

        rt.update(|s, tx| {
            s.trigger_in_dialog = true;
            dialog().dispatch(s, Input::Open(Opener::Programmatic), tx);
        });
        settle(&mut rt);
        assert!(mounted(&rt, "filters-popup"), "it moved with its trigger");

        rt.update(|s, tx| {
            dialog().dispatch(s, Input::Close(CloseReason::Programmatic), tx);
            s.trigger_in_dialog = false;
        });
        rt.frame(FRAME);
        assert!(!mounted(&rt, "dialog-popup"));
        assert!(
            !mounted(&rt, "filters-popup"),
            "the popover inside the dialog closed with it, not a frame later when focus left"
        );
    }
}
