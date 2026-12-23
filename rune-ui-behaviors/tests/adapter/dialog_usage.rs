use crate::common;

use common::drive::*;
use common::{FRUIT, Fruit};
use rune::{
    Cx, El, Env, Key, KeyEvent, Mods, Runtime, TextEdit, TextStyle, Transition, Tx, col, el, text,
    text_input,
};
use rune_ui_behaviors::{
    AppDialog, Dialog, Layer, Panel, PartKey, Select as RuneSelect, Tabs, Window, lens, window,
};
use ui_behaviors::popup::{CloseReason, Input, Opener};
use ui_behaviors::{Overlays, Select};

const WINDOW: Window<App> = window!(App => overlays);
const KEEP: PartKey = PartKey("keep");

#[derive(Clone, Copy, Default, PartialEq)]
enum Content {
    #[default]
    Full,
    TitleOnly,
    Autofocus,
    Untitled,
}

struct App {
    overlays: Overlays,
    fruits: Vec<Fruit>,
    fruit: Select<&'static str>,
    tabs: ui_behaviors::Tabs<&'static str>,
    show_shortcuts: bool,
    name: TextEdit,
    note: TextEdit,
    content: Content,
    cancel_marks: usize,
    discard_asks_for_focus: bool,
    locked: bool,
    log: Vec<String>,
    outside: usize,
}

fn settings() -> Dialog<App> {
    Dialog::new("settings", WINDOW)
        .transition(Transition::none())
        .surface(|_| col().size(260.0, 280.0))
        .dismissible(|s: &App| !s.locked)
        .on_dismiss_refused(|s: &mut App, reason, _| s.log.push(format!("refused {reason:?}")))
}

fn confirm() -> Dialog<App> {
    Dialog::alert("confirm", WINDOW, KEEP)
        .transition(Transition::none())
        .surface(|_| col().size(200.0, 120.0))
}

fn fruit() -> RuneSelect<App, Vec<Fruit>> {
    RuneSelect::new("fruit", WINDOW, lens!(App => fruits, fruit)).transition(Transition::none())
}

fn close(dialog: fn() -> Dialog<App>) -> impl Fn(&mut App, &mut Tx) + 'static {
    move |s: &mut App, tx: &mut Tx| {
        dialog().dispatch(s, Input::Close(CloseReason::Programmatic), tx)
    }
}

fn field(key: &str, edit: &TextEdit) -> El {
    text_input(edit, TextStyle::new(14.0, 400.0))
        .key(key)
        .size(160.0, 24.0)
        .single_line()
}

fn confirm_content(s: &App, inner: &mut Layer<App>) -> El {
    let discard = button("discard").on_press(close(settings));
    let discard = if s.discard_asks_for_focus {
        discard.autofocus()
    } else {
        discard
    };
    let mut body = col()
        .child(inner.title(text("Discard changes?")))
        .child(discard);
    for _ in 0..s.cancel_marks {
        body = body.child(inner.cancel(KEEP, button("keep").on_press(close(confirm))));
    }
    body
}

fn settings_content(s: &App, cx: &mut Cx<App>, inner: &mut Layer<App>) -> El {
    let done = button("done").on_press(close(settings));
    let title = match s.content {
        Content::Untitled => return col().child(done),
        Content::TitleOnly => return col().child(inner.title(text("Settings"))),
        Content::Full | Content::Autofocus => inner.title(text("Settings")),
    };
    let name = inner.field(field("name", &s.name).on_edit(|s: &mut App| &mut s.name));
    let note = field("note", &s.note).on_edit(|s: &mut App| &mut s.note);
    let apply = match s.content {
        Content::Autofocus => button("apply").autofocus(),
        _ => button("apply"),
    };
    let fruit = fruit().view(s, cx, "Fruit", inner);
    let confirm = confirm().view(s, cx, "Discard", inner, |s, _, inner| {
        confirm_content(s, inner)
    });
    col()
        .child(title)
        .child(inner.description(text("Changes apply at once.")))
        .child(name)
        .child(note)
        .child(fruit)
        .child(apply)
        .child(confirm)
        .child(done)
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let mut layer = Layer::new(WINDOW, s);
    let settings = settings().view(s, cx, "Settings", &mut layer, settings_content);
    let outside = el()
        .key("outside")
        .role("button")
        .label(s.outside.to_string())
        .size(120.0, 24.0)
        .on_press(|s: &mut App| s.outside += 1);
    let page = col()
        .child(outside)
        .child(button("before"))
        .child(settings)
        .child(button("after"));
    layer
        .mount(page)
        .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
}

fn runtime(content: Content, cancel_marks: usize) -> Runtime<App> {
    runtime_over(view, content, cancel_marks)
}

fn runtime_over(
    view: fn(&App, &mut Cx<App>) -> El,
    content: Content,
    cancel_marks: usize,
) -> Runtime<App> {
    let app = App {
        overlays: Overlays::new(),
        fruits: FRUIT.map(Fruit::from).into(),
        fruit: Select::new(Some("Banana")),
        tabs: ui_behaviors::Tabs::new(Some("Apple"))
            .with_activation(ui_behaviors::tabs::Activation::Manual),
        show_shortcuts: true,
        name: TextEdit::default(),
        note: TextEdit::default(),
        content,
        cancel_marks,
        discard_asks_for_focus: false,
        locked: false,
        log: Vec::new(),
        outside: 0,
    };
    let mut rt = Runtime::new(app, view, (480.0, 420.0), Env::default());
    rt.poll = Some(|s: &mut App, now, tx| WINDOW.poll(s, now, tx));
    rt.set_full_keyboard_access(true);
    rt.frame(0.0);
    rt
}

fn opened(content: Content) -> Runtime<App> {
    let mut rt = runtime(content, 1);
    focus(&mut rt, "settings");
    plain(&mut rt, Key::Enter);
    assert!(has(&rt, "settings-popup"));
    rt
}

fn confirming() -> Runtime<App> {
    let mut rt = opened(Content::Full);
    focus(&mut rt, "confirm");
    plain(&mut rt, Key::Enter);
    assert!(has(&rt, "confirm-popup"));
    rt
}

fn log(rt: &Runtime<App>) -> String {
    rt.state.log.join("\n")
}

#[test]
fn a_dialog_is_modal_named_by_its_title_and_described_by_its_description() {
    let rt = opened(Content::Full);
    let dialog = node(&rt, "settings-popup");
    assert_eq!(dialog["role"], "dialog");
    assert_eq!(dialog["name"], "Settings");
    assert_eq!(dialog["description"], "Changes apply at once.");
    assert!(states(&dialog).contains(&"modal"), "{dialog:#}");
    let (x, y) = center(&rt, "settings-popup");
    assert_eq!((x, y), (240.0, 210.0), "centered in the window");
}

#[test]
fn focus_opens_on_autofocus_then_the_first_stop_then_the_dialog_itself() {
    let cases = [
        (Content::Autofocus, "apply(ring)"),
        (Content::Full, "name(ring)"),
        (Content::TitleOnly, "settings-popup(ring)"),
    ];
    for (content, lands) in cases {
        assert_eq!(focused(&opened(content)), lands);
    }
}

#[test]
fn an_alert_dialog_has_its_role_and_opens_on_its_cancel_action() {
    let rt = confirming();
    let alert = node(&rt, "confirm-popup");
    assert_eq!(alert["role"], "alert-dialog");
    assert_eq!(alert["name"], "Discard changes?");
    assert!(states(&alert).contains(&"modal"), "{alert:#}");
    assert_eq!(
        focused(&rt),
        "confirm/keep(ring)",
        "not on `discard`, the first Tab stop"
    );
}

#[test]
fn an_alert_dialog_opens_on_its_cancel_action_past_a_destructive_autofocus() {
    let mut rt = opened(Content::Full);
    rt.update(|s, _| s.discard_asks_for_focus = true);
    focus(&mut rt, "confirm");
    plain(&mut rt, Key::Enter);
    assert_eq!(focused(&rt), "confirm/keep(ring)");

    plain(&mut rt, Key::Escape);
    assert!(!has(&rt, "confirm-popup"));
    click(&mut rt, "confirm");
    assert_eq!(focused(&rt), "confirm/keep", "a press opens it there too");
}

#[test]
fn tab_wraps_both_ways_inside_the_dialog() {
    let mut rt = opened(Content::Full);
    key(&mut rt, Key::Tab, SHIFT);
    assert_eq!(focused(&rt), "done(ring)");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "name(ring)");
}

#[test]
fn a_key_preview_the_app_gives_the_dialogs_surface_hears_keys_before_the_dialog() {
    fn previewed() -> Dialog<App> {
        Dialog::new("settings", WINDOW)
            .transition(Transition::none())
            .surface(|_| {
                let preview = |s: &mut App, ev: &KeyEvent, _: &mut Tx| {
                    s.log.push(format!("{:?} shift={}", ev.key, ev.mods.shift));
                    true
                };
                col().size(260.0, 130.0).on_key_preview(preview)
            })
    }
    fn view(s: &App, cx: &mut Cx<App>) -> El {
        let mut layer = Layer::new(WINDOW, s);
        let dialog = previewed().view(s, cx, "Settings", &mut layer, |s, _, inner| {
            col()
                .child(inner.title(text("Settings")))
                .child(field("name", &s.name).on_edit(|s: &mut App| &mut s.name))
                .child(button("done"))
        });
        layer.mount(col().child(dialog)).unwrap()
    }
    let mut rt = runtime_over(view, Content::Full, 0);
    rt.update(|s, tx| previewed().dispatch(s, Input::Open(Opener::Programmatic), tx));
    rt.frame(FRAME);
    for (pressed, mods) in [
        (Key::Tab, Mods::default()),
        (Key::Tab, SHIFT),
        (Key::Text("x".into()), Mods::default()),
    ] {
        focus(&mut rt, "name");
        key(&mut rt, pressed, mods);
        assert_eq!(focused(&rt), "name(ring)", "the preview took it");
    }
    assert_eq!(
        log(&rt),
        "Tab shift=false\nTab shift=true\nText(\"x\") shift=false"
    );
    assert!(rt.state.name.text.is_empty());
}

#[test]
fn escape_closes_and_focus_returns_to_the_trigger() {
    let mut rt = opened(Content::Full);
    focus(&mut rt, "apply");
    plain(&mut rt, Key::Escape);
    assert!(!has(&rt, "settings-popup"));
    assert_eq!(focused(&rt), "settings(ring)");

    click(&mut rt, "settings");
    assert!(has(&rt, "settings-popup"));
    plain(&mut rt, Key::Escape);
    assert_eq!(focused(&rt), "settings", "a press opened it: no ring");
}

#[test]
fn a_refused_escape_is_consumed_and_reported_and_focus_stays() {
    let mut rt = opened(Content::Full);
    rt.state.locked = true;
    focus(&mut rt, "apply");
    plain(&mut rt, Key::Escape);
    assert!(has(&rt, "settings-popup"));
    assert_eq!(focused(&rt), "apply(ring)");
    assert_eq!(log(&rt), "refused Escape");

    rt.state.locked = false;
    plain(&mut rt, Key::Escape);
    assert!(!has(&rt, "settings-popup"));
}

#[test]
fn escape_in_a_field_built_with_the_helper_is_refused_without_moving_focus_or_text() {
    let mut rt = opened(Content::Full);
    rt.state.locked = true;
    typed(&mut rt, "draft");
    plain(&mut rt, Key::Escape);
    assert!(has(&rt, "settings-popup"));
    assert_eq!(focused(&rt), "name(ring)");
    assert_eq!(rt.state.name.text, "draft");
    assert_eq!(log(&rt), "refused Escape");

    rt.state.locked = false;
    plain(&mut rt, Key::Escape);
    assert!(!has(&rt, "settings-popup"));
    assert_eq!(focused(&rt), "settings(ring)");
}

#[test]
fn escape_in_a_raw_field_closes_too_and_a_refusal_puts_focus_on_the_initial_focus() {
    let mut rt = opened(Content::Full);
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "note(ring)");
    rt.state.locked = true;
    plain(&mut rt, Key::Escape);
    assert!(has(&rt, "settings-popup"));
    assert_eq!(log(&rt), "refused Escape");
    assert_eq!(focused(&rt), "name(ring)", "Rune cleared focus first");

    rt.state.locked = false;
    plain(&mut rt, Key::Tab);
    plain(&mut rt, Key::Escape);
    assert!(!has(&rt, "settings-popup"));
    assert_eq!(focused(&rt), "settings(ring)");
}

#[test]
fn an_outside_press_closes_a_dialog_on_press_down_and_reaches_nothing() {
    let mut rt = opened(Content::Full);
    let (x, y) = center(&rt, "outside");
    rt.pointer_down(x, y);
    rt.frame(FRAME);
    assert!(!has(&rt, "settings-popup"), "before the release");
    rt.pointer_up(x, y);
    rt.frame(FRAME);
    assert_eq!(node(&rt, "outside")["name"], "0");
    assert_eq!(focused(&rt), "settings");
}

#[test]
fn a_refused_outside_press_keeps_the_dialog_and_is_reported() {
    let mut rt = opened(Content::Full);
    rt.state.locked = true;
    click(&mut rt, "outside");
    assert!(has(&rt, "settings-popup"));
    assert_eq!(log(&rt), "refused OutsidePress(Blocked)");
}

#[test]
fn an_outside_press_never_closes_an_alert_dialog() {
    let mut rt = confirming();
    let (x, y) = center(&rt, "outside");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert!(has(&rt, "confirm-popup"));
    assert_eq!(focused(&rt), "confirm/keep");
}

#[test]
fn a_close_button_closes_it_and_focus_returns_to_the_trigger() {
    let mut rt = opened(Content::Full);
    focus(&mut rt, "done");
    space(&mut rt);
    assert!(!has(&rt, "settings-popup"));
    assert_eq!(focused(&rt), "settings(ring)");
}

#[test]
fn a_dialog_opened_from_a_dialog_takes_one_escape_per_level() {
    let mut rt = confirming();
    assert!(
        !has(&rt, "settings-popup"),
        "Rune's tree keeps the top modal"
    );
    plain(&mut rt, Key::Escape);
    assert!(!has(&rt, "confirm-popup") && has(&rt, "settings-popup"));
    assert_eq!(focused(&rt), "confirm(ring)");
    plain(&mut rt, Key::Escape);
    assert!(!has(&rt, "settings-popup"));
    assert_eq!(focused(&rt), "settings(ring)");
}

#[test]
fn the_inner_dialog_can_close_the_outer_one_and_both_go_in_one_commit() {
    let mut rt = confirming();
    key(&mut rt, Key::Tab, SHIFT);
    assert_eq!(focused(&rt), "discard(ring)");
    space(&mut rt);
    assert!(!has(&rt, "confirm-popup") && !has(&rt, "settings-popup"));
    assert_eq!(focused(&rt), "settings(ring)");

    plain(&mut rt, Key::Enter);
    assert!(has(&rt, "settings-popup"));
    assert!(
        !has(&rt, "confirm-popup"),
        "it closed as state, not only on screen"
    );
    assert_eq!(focused(&rt), "name(ring)");
}

#[test]
#[should_panic(expected = "dialog \"settings\" has no title")]
fn a_dialog_without_a_title_is_stopped_at_the_mount() {
    opened(Content::Untitled);
}

#[test]
#[should_panic(expected = "marked its cancel part \"keep\" 0 times")]
fn an_alert_dialog_that_marks_no_cancel_part_is_stopped_at_the_mount() {
    let mut rt = runtime(Content::Full, 0);
    focus(&mut rt, "settings");
    plain(&mut rt, Key::Enter);
    focus(&mut rt, "confirm");
    plain(&mut rt, Key::Enter);
}

#[test]
#[should_panic(expected = "marked its cancel part \"keep\" 2 times")]
fn an_alert_dialog_that_marks_two_cancel_parts_is_stopped_at_the_mount() {
    let mut rt = runtime(Content::Full, 2);
    focus(&mut rt, "settings");
    plain(&mut rt, Key::Enter);
    focus(&mut rt, "confirm");
    plain(&mut rt, Key::Enter);
}

fn picking() -> Runtime<App> {
    let mut rt = opened(Content::Full);
    focus(&mut rt, "fruit");
    plain(&mut rt, Key::Down);
    assert_eq!(focused(&rt), "fruit/row/Banana(ring)");
    rt
}

#[test]
fn tab_in_a_select_inside_a_dialog_closes_it_and_moves_on_inside_the_dialog() {
    let mut rt = picking();
    plain(&mut rt, Key::Tab);
    assert!(!has(&rt, "fruit-popup") && has(&rt, "settings-popup"));
    assert_eq!(focused(&rt), "apply(ring)", "the control after the select");
}

#[test]
fn a_select_inside_a_dialog_and_the_dialog_each_close_on_their_own_escape() {
    let mut rt = picking();
    plain(&mut rt, Key::Escape);
    assert!(!has(&rt, "fruit-popup") && has(&rt, "settings-popup"));
    assert_eq!(focused(&rt), "fruit(ring)");
    plain(&mut rt, Key::Escape);
    assert!(!has(&rt, "settings-popup"));
    assert_eq!(focused(&rt), "settings(ring)");
}

#[test]
fn closing_a_dialog_closes_the_select_open_inside_it() {
    let mut rt = picking();
    rt.update(close(settings));
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert!(!has(&rt, "fruit-popup") && !has(&rt, "settings-popup"));
    assert_eq!(focused(&rt), "settings", "no key closed it: no ring");

    plain(&mut rt, Key::Enter);
    assert!(has(&rt, "settings-popup") && !has(&rt, "fruit-popup"));
    assert!(states(&node(&rt, "fruit")).contains(&"collapsed"));
}

#[test]
fn a_press_on_the_dialog_closes_only_the_select_open_inside_it() {
    let mut rt = picking();
    click(&mut rt, "apply");
    assert!(!has(&rt, "fruit-popup") && has(&rt, "settings-popup"));
}

#[test]
fn window_blur_closes_the_select_inside_a_dialog_and_leaves_the_dialog() {
    let mut rt = picking();
    rt.window_focus(true);
    rt.frame(FRAME);
    rt.window_focus(false);
    rt.frame(FRAME);
    rt.frame(FRAME);
    assert!(!has(&rt, "fruit-popup") && has(&rt, "settings-popup"));
}

fn shortcuts() -> AppDialog<App> {
    settings().align_top(32.0).without_trigger()
}

fn warning() -> AppDialog<App> {
    confirm().without_trigger()
}

fn shortcuts_view(s: &App, cx: &mut Cx<App>) -> El {
    let mut layer = Layer::new(WINDOW, s).on_key(|s, ev, tx| {
        if ev.key != Key::Function(1) || !s.show_shortcuts {
            return false;
        }
        shortcuts().open(s, tx);
        true
    });
    let tabs = Tabs::new("pages", lens!(App => fruits, tabs))
        .tab(|_, tab| text(tab.label.to_string()).size(76.0, 24.0))
        .view(s, cx, "Pages", layer.direction(), |_| {
            Panel::Static(text("Page"))
        });
    if s.show_shortcuts {
        shortcuts().view(s, cx, &mut layer, |s, cx, inner| {
            warning().view(s, cx, inner, |_, _, alert| {
                col()
                    .child(alert.title(text("Reset shortcuts?")))
                    .child(button("reset").autofocus())
                    .child(alert.cancel(
                        KEEP,
                        button("keep").on_press(|s: &mut App, tx: &mut Tx| warning().close(s, tx)),
                    ))
            });
            col()
                .child(inner.title(text("Shortcuts")))
                .child(button("first").on_press(|s: &mut App, tx: &mut Tx| warning().open(s, tx)))
                .child(button("last").on_press(|s: &mut App, tx: &mut Tx| shortcuts().close(s, tx)))
        });
    }
    layer
        .mount(col().child(tabs.list).children(tabs.panel))
        .unwrap()
}

#[test]
fn shortcut_escape_restores_the_focused_tab_without_selecting_it() {
    let mut rt = runtime_over(shortcuts_view, Content::Full, 1);
    focus(&mut rt, "pages/tab/Apple");
    plain(&mut rt, Key::End);
    assert_eq!(focused(&rt), "pages/tab/Cherry(ring)");
    plain(&mut rt, Key::Function(1));
    assert_eq!(focused(&rt), "first(ring)");
    plain(&mut rt, Key::Escape);
    assert_eq!(focused(&rt), "pages/tab/Cherry(ring)");
    assert_eq!(rt.state.tabs.selected(&rt.state.fruits), Some(0));
}

#[test]
fn shortcut_alert_opens_on_cancel_with_a_ring() {
    let mut rt = showing_shortcuts();
    space(&mut rt);
    assert_eq!(focused(&rt), "confirm/keep(ring)");
}

fn showing_shortcuts() -> Runtime<App> {
    let mut rt = runtime_over(shortcuts_view, Content::Full, 1);
    focus(&mut rt, "pages/tab/Apple");
    plain(&mut rt, Key::Function(1));
    assert!(shortcuts().is_open(&rt.state));
    rt
}

#[test]
fn shortcut_sheet_is_centered_at_its_top_inset_without_any_trigger() {
    let rt = showing_shortcuts();
    assert!(!mounted(&rt, "settings"));
    assert!(!mounted(&rt, "confirm"));
    assert_eq!(rect(&rt, "settings-popup"), [110.0, 32.0, 260.0, 280.0]);
    let sheet = node(&rt, "settings-popup");
    assert_eq!(sheet["name"], "Shortcuts");
    assert!(states(&sheet).contains(&"modal"));
}

#[test]
fn shortcut_sheet_traps_tab_in_both_directions() {
    let mut rt = showing_shortcuts();
    key(&mut rt, Key::Tab, SHIFT);
    assert_eq!(focused(&rt), "last(ring)");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "first(ring)");
}

#[test]
fn shortcut_escape_closes_one_level_at_a_time() {
    let mut rt = showing_shortcuts();
    space(&mut rt);
    assert!(warning().is_open(&rt.state));
    plain(&mut rt, Key::Escape);
    assert!(!warning().is_open(&rt.state));
    assert!(shortcuts().is_open(&rt.state));
    assert_eq!(focused(&rt), "first(ring)");
    plain(&mut rt, Key::Escape);
    assert_eq!(focused(&rt), "pages/tab/Apple(ring)");
}

#[test]
fn shortcut_alert_ignores_outside_presses_and_pointer_open_has_no_ring() {
    let mut rt = showing_shortcuts();
    click(&mut rt, "first");
    assert_eq!(focused(&rt), "confirm/keep");
    click(&mut rt, "pages/tab/Cherry");
    assert!(warning().is_open(&rt.state));
    assert_eq!(focused(&rt), "confirm/keep");
    assert_eq!(rt.state.tabs.selected(&rt.state.fruits), Some(0));
    click(&mut rt, "confirm/keep");
    assert_eq!(focused(&rt), "first");
}

#[test]
fn shortcut_removed_from_the_view_closes_without_a_stale_open() {
    let mut rt = showing_shortcuts();
    rt.update(|s, _| s.show_shortcuts = false);
    settle(&mut rt);
    assert!(!shortcuts().is_open(&rt.state));
    assert_eq!(focused(&rt), "pages/tab/Apple(ring)");
    rt.update(|s, _| s.show_shortcuts = true);
    settle(&mut rt);
    assert!(!mounted(&rt, "settings-popup"));
}

#[test]
fn shortcut_app_close_and_reopen_restores_each_opener() {
    let mut rt = showing_shortcuts();
    click(&mut rt, "last");
    assert_eq!(focused(&rt), "pages/tab/Apple");
    focus(&mut rt, "pages/tab/Cherry");
    rt.update(|s, tx| shortcuts().open(s, tx));
    settle(&mut rt);
    assert_eq!(focused(&rt), "first(ring)");
    rt.update(|s, tx| shortcuts().close(s, tx));
    settle(&mut rt);
    assert_eq!(focused(&rt), "pages/tab/Cherry(ring)");
}

#[test]
fn shortcut_closing_the_parent_also_closes_its_alert() {
    let mut rt = showing_shortcuts();
    space(&mut rt);
    assert!(warning().is_open(&rt.state));
    rt.update(|s, tx| shortcuts().close(s, tx));
    settle(&mut rt);
    assert!(!warning().is_open(&rt.state));
    assert!(!shortcuts().is_open(&rt.state));
    assert_eq!(focused(&rt), "pages/tab/Apple(ring)");
}

#[test]
fn shortcut_refusing_escape_keeps_focus_until_the_app_closes_the_dialog() {
    let mut rt = showing_shortcuts();
    rt.state.locked = true;
    plain(&mut rt, Key::Tab);
    plain(&mut rt, Key::Escape);
    assert_eq!(log(&rt), "refused Escape");
    assert_eq!(focused(&rt), "last(ring)");
    rt.update(|s, tx| shortcuts().close(s, tx));
    settle(&mut rt);
    assert_eq!(focused(&rt), "pages/tab/Apple(ring)");
}

#[test]
fn shortcut_outside_press_restores_focus_without_activating_the_tab_under_it() {
    let mut rt = showing_shortcuts();
    click(&mut rt, "pages/tab/Cherry");
    assert!(!shortcuts().is_open(&rt.state));
    assert_eq!(focused(&rt), "pages/tab/Apple");
    assert_eq!(rt.state.tabs.selected(&rt.state.fruits), Some(0));
}

#[test]
fn shortcut_on_a_dialog_with_a_trigger_can_restore_previous_focus_too() {
    fn view(s: &App, cx: &mut Cx<App>) -> El {
        let mut layer = Layer::new(WINDOW, s);
        let trigger = settings().returns_focus_where_it_was().view(
            s,
            cx,
            "Settings",
            &mut layer,
            settings_content,
        );
        layer
            .mount(col().child(button("before")).child(trigger))
            .unwrap()
    }
    let mut rt = runtime_over(view, Content::Full, 1);
    focus(&mut rt, "before");
    rt.update(|s, tx| {
        settings()
            .returns_focus_where_it_was()
            .dispatch(s, Input::Open(Opener::Programmatic), tx)
    });
    settle(&mut rt);
    assert!(mounted(&rt, "settings-popup"));
    plain(&mut rt, Key::Escape);
    assert_eq!(focused(&rt), "before(ring)");
}

#[test]
fn popups_opened_in_a_dialog_again_and_again_stay_over_it() {
    let mut rt = opened(Content::Full);
    for _ in 0..4 {
        for (trigger, shown, target) in [
            ("fruit", "fruit-popup", "fruit/row/Banana(ring)"),
            ("confirm", "confirm-popup", "confirm/keep(ring)"),
        ] {
            focus(&mut rt, trigger);
            plain(&mut rt, Key::Enter);
            assert!(has(&rt, shown));
            assert_eq!(focused(&rt), target);
            assert!(!has(&rt, "outside"));
            if trigger == "confirm" {
                assert!(!has(&rt, "settings-popup"));
                plain(&mut rt, Key::Tab);
                assert_eq!(focused(&rt), "discard(ring)");
                plain(&mut rt, Key::Tab);
                assert_eq!(focused(&rt), target);
            }
            plain(&mut rt, Key::Escape);
            assert!(!has(&rt, shown));
            assert!(has(&rt, "settings-popup"));
            assert_eq!(focused(&rt), format!("{trigger}(ring)"));
        }
        plain(&mut rt, Key::Escape);
        assert_eq!(focused(&rt), "settings(ring)");
        plain(&mut rt, Key::Enter);
    }
}

#[test]
fn an_alert_whose_surface_is_raised_takes_and_returns_focus() {
    fn custom(s: &App, cx: &mut Cx<App>) -> El {
        let mut layer = Layer::new(WINDOW, s);
        let trigger = settings().view(s, cx, "Settings", &mut layer, |s, cx, inner| {
            let alert = confirm().surface(|_| col().size(200.0, 120.0).raise());
            let confirm = alert.view(s, cx, "Discard", inner, |s, _, inner| {
                confirm_content(s, inner)
            });
            col().child(inner.title(text("Settings"))).child(confirm)
        });
        layer.mount(col().child(trigger)).unwrap()
    }
    let mut rt = runtime_over(custom, Content::Full, 1);
    focus(&mut rt, "settings");
    plain(&mut rt, Key::Enter);
    focus(&mut rt, "confirm");
    plain(&mut rt, Key::Enter);
    assert_eq!(focused(&rt), "confirm/keep(ring)");
    assert!(has(&rt, "confirm-popup"));
    plain(&mut rt, Key::Escape);
    assert_eq!(focused(&rt), "confirm(ring)");
}

#[test]
fn an_alert_opened_in_a_dialog_whose_surface_is_raised_takes_focus() {
    fn custom(s: &App, cx: &mut Cx<App>) -> El {
        let mut layer = Layer::new(WINDOW, s);
        let dialog = settings().surface(|_| col().size(260.0, 280.0).raise());
        let trigger = dialog.view(s, cx, "Settings", &mut layer, settings_content);
        layer.mount(col().child(trigger)).unwrap()
    }
    let mut rt = runtime_over(custom, Content::Full, 1);
    focus(&mut rt, "settings");
    plain(&mut rt, Key::Enter);
    focus(&mut rt, "confirm");
    plain(&mut rt, Key::Enter);
    assert_eq!(
        focused(&rt),
        "confirm/keep(ring)",
        "inner exposed {}, outer exposed {}",
        has(&rt, "confirm-popup"),
        has(&rt, "settings-popup")
    );
    assert!(has(&rt, "confirm-popup"));
    plain(&mut rt, Key::Escape);
    assert_eq!(focused(&rt), "confirm(ring)");
}

#[test]
fn an_element_the_page_raises_later_stays_under_the_overlays() {
    fn custom(s: &App, _: &mut Cx<App>) -> El {
        let mut layer = Layer::new(WINDOW, s);
        let button = |k: &'static str| {
            el().key(k)
                .role("button")
                .label(k)
                .size(100.0, 100.0)
                .on_press(move |s: &mut App| s.log.push(k.into()))
        };
        layer.overlay(button("first").absolute(5.0, 5.0));
        layer.overlay(button("later").absolute(5.0, 5.0));
        layer
            .mount(col().children(s.locked.then(|| button("page").raise())))
            .unwrap()
    }
    let mut rt = runtime_over(custom, Content::Full, 1);
    rt.update(|s, _| s.locked = true);
    rt.frame(FRAME);
    click(&mut rt, "later");
    assert_eq!(rt.state.log, ["later"]);
}
