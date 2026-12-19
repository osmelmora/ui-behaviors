use std::time::Duration;

use crate::common;

use common::drive::*;
use common::{FRUIT, Fruit};
use rune::{
    Cx, El, Env, Key, KeyEvent, Keymap, Runtime, TextEdit, TextStyle, Transition, Tx, col, el,
    text, text_input,
};
use rune_ui_behaviors::{Dialog, Layer, Popover, Select as RuneSelect, Window, lens, window};
use ui_behaviors::popup::{CloseReason, Input, Opener};
use ui_behaviors::{Overlays, Select};

const WINDOW: Window<App> = window!(App => overlays);

#[derive(Clone, Copy, Default, PartialEq)]
enum Content {
    #[default]
    Full,
    Empty,
    RawField,
    /// A popover open inside it.
    Nested,
    /// A button that resends a message, and what its press leaves of it.
    Resend(Resent),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Resent {
    /// The word "Sent" takes its place.
    Replaced,
    /// It stays, disabled.
    Disabled,
    /// "Sent" takes its place, and a Done button below it stays.
    ReplacedAboveDone,
}

struct App {
    overlays: Overlays,
    fruits: Vec<Fruit>,
    fruit: Select<&'static str>,
    name: TextEdit,
    mail: TextEdit,
    content: Content,
    resent: bool,
    modal: bool,
    in_dialog: bool,
    outside: usize,
    kept: usize,
    /// A control that keeps focus where it is, drawn over the trigger.
    cover: bool,
    /// The popover names where focus opens, with `aim`.
    aiming: bool,
    aim: Option<&'static str>,
    /// Asking where focus opens fills an empty popover.
    aim_fills: bool,
    /// Times the popover asked where focus opens.
    aims: usize,
    /// The popover's own name.
    dialog_label: Option<&'static str>,
    /// The app's key preview on the surface takes Tab and resends, as a press on Resend does.
    tab_resends: bool,
}

impl Default for App {
    fn default() -> Self {
        App {
            overlays: Overlays::new(),
            fruits: FRUIT.map(Fruit::from).into(),
            fruit: Select::new(Some("Banana")),
            name: TextEdit::default(),
            mail: TextEdit::default(),
            content: Content::Full,
            resent: false,
            modal: false,
            in_dialog: false,
            outside: 0,
            kept: 0,
            cover: false,
            aiming: false,
            aim: None,
            aim_fills: false,
            aims: 0,
            dialog_label: None,
            tab_resends: false,
        }
    }
}

fn filters(modal: bool) -> Popover<App> {
    Popover::new("filters", WINDOW)
        .modal(modal)
        .transition(Transition::none())
        .surface(|_| {
            col()
                .size(200.0, 200.0)
                .on_key_preview(|s: &mut App, ev: &KeyEvent, _: &mut Tx| {
                    let takes = ev.key == Key::Tab && s.tab_resends;
                    s.resent |= takes;
                    takes
                })
        })
}

/// The app's choices for the popover: where focus opens and its own name.
fn chosen(popover: Popover<App>, s: &App) -> Popover<App> {
    let popover = match s.aiming {
        true => popover.initial_focus(|s: &mut App, _: &mut Tx| {
            s.aims += 1;
            if s.aim_fills {
                s.content = Content::Full;
            }
            s.aim.map(str::to_owned)
        }),
        false => popover,
    };
    match s.dialog_label {
        Some(label) => popover.label(move |_| label.to_owned()),
        None => popover,
    }
}

fn sub() -> Popover<App> {
    Popover::new("sub", WINDOW)
        .transition(Transition::none())
        .surface(|_| col().size(160.0, 80.0))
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

/// A control in a popover's content that keeps focus where it is.
fn kept(key: String, s: &App) -> El {
    el().key(key)
        .role("button")
        .label(s.kept.to_string())
        .size(120.0, 24.0)
        .preserve_focus_on_press(true)
        .on_press(|s: &mut App| s.kept += 1)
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
        Content::Nested => col().child(kept(inner.key("held"), s)).child(sub().view(
            s,
            cx,
            "More",
            inner,
            |s, _, inner| col().child(kept(inner.key("held"), s)),
        )),
        Content::Resend(resent) => resend(s, inner, resent),
        Content::RawField => col()
            .child(button(&inner.key("ripe")))
            .child(field("mail", &s.mail).on_edit(|s: &mut App| &mut s.mail))
            .child(button("apply")),
        Content::Full => col()
            .child(button(&inner.key("ripe")))
            .child(button("apply"))
            .child(inner.field(field("name", &s.name).on_edit(|s: &mut App| &mut s.name)))
            .child(fruit().view(s, cx, "Fruit", inner))
            .child(button(&inner.key("last"))),
    }
}

fn resend(s: &App, inner: &Layer<App>, resent: Resent) -> El {
    let button = |name: &str| button(&inner.key(name));
    let resend = button("resend")
        .on_press(|s: &mut App| s.resent = true)
        .key_context("Resend")
        .on_action_id("resend.later", |_: &mut App, _: &mut Tx| true);
    let resend = match (s.resent, resent) {
        (false, _) => resend,
        (true, Resent::Disabled) => resend.disabled(true),
        (true, Resent::Replaced | Resent::ReplacedAboveDone) => text("Sent"),
    };
    let done = (resent == Resent::ReplacedAboveDone).then(|| button("done"));
    col().child(resend).children(done)
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let mut layer = Layer::new(WINDOW, s);
    let popover = chosen(filters(s.modal), s);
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
    let widget = match s.cover {
        true => el().child(widget).child(
            el().key("cover")
                .role("button")
                .label(s.kept.to_string())
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .preserve_focus_on_press(true)
                .on_press(|s: &mut App| s.kept += 1),
        ),
        false => widget,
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
    for stop in ["apply(ring)", "name(ring)", "fruit(ring)"] {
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
fn in_a_resting_window_a_press_outside_closes_it() {
    let mut rt = opened(Content::Full);
    let (x, y) = center(&rt, "outside");
    resting(&mut rt, |rt| {
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
    });
    assert!(
        !open(&rt),
        "focus leaving the surface asked for the poll that closes it"
    );
    assert_eq!(focused(&rt), "outside");
}

#[test]
fn in_a_resting_window_tab_from_the_last_stop_closes_it_and_moves_past_the_trigger() {
    let mut rt = opened(Content::Full);
    focus(&mut rt, "filters/last");
    resting_key(&mut rt, Key::Tab, rune::Mods::default());
    assert!(!open(&rt), "the end edge asked for the poll that closes it");
    assert_eq!(focused(&rt), "after(ring)");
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
    for target in ["filters/last", "apply", "name", "apply"] {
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
fn a_press_that_moves_no_focus_closes_it_and_focus_goes_back_to_the_trigger() {
    let mut rt = opened(Content::Full);
    click(&mut rt, "kept");
    settle(&mut rt);
    assert_eq!(node(&rt, "kept")["name"], "1", "the press went through");
    assert!(!open(&rt));
    assert_eq!(focused(&rt), "filters");
}

#[test]
fn a_press_that_moves_no_focus_closes_it_after_one_inside_in_the_same_frame() {
    let mut rt = opened(Content::Full);
    let (inside, kept) = (center(&rt, "apply"), center(&rt, "kept"));
    for (x, y) in [inside, kept] {
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
    }
    settle(&mut rt);
    assert_eq!(node(&rt, "kept")["name"], "1", "both presses went through");
    assert!(!open(&rt), "the second press landed outside");
    assert_eq!(focused(&rt), "filters");
}

#[test]
fn a_press_on_a_control_drawn_over_the_trigger_is_outside() {
    let mut rt = opened(Content::Full);
    rt.update(|s, _| s.cover = true);
    settle(&mut rt);
    assert!(open(&rt));
    let (x, y) = center(&rt, "filters");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(&mut rt);
    assert_eq!(node(&rt, "cover")["name"], "1", "the cover took the press");
    assert!(!open(&rt), "it landed on the cover, not the trigger");
    assert_eq!(focused(&rt), "filters");
}

#[test]
fn a_press_in_a_popover_open_inside_keeps_it_and_one_in_it_closes_only_that_one() {
    let mut rt = opened(Content::Nested);
    click(&mut rt, "sub");
    settle(&mut rt);
    assert!(mounted(&rt, "sub-popup"));
    click(&mut rt, "sub/held");
    settle(&mut rt);
    assert_eq!(node(&rt, "sub/held")["name"], "1");
    assert!(mounted(&rt, "sub-popup"), "the press was inside the child");
    assert!(open(&rt), "so it was inside the parent");

    click(&mut rt, "filters/held");
    settle(&mut rt);
    assert_eq!(node(&rt, "filters/held")["name"], "2");
    assert!(
        !mounted(&rt, "sub-popup"),
        "a press on the parent is outside the child"
    );
    assert!(open(&rt), "and inside the parent");
}

#[test]
fn in_a_resting_window_a_press_that_moves_no_focus_closes_it() {
    let mut rt = opened(Content::Full);
    let (x, y) = center(&rt, "kept");
    resting(&mut rt, |rt| {
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
    });
    assert!(!open(&rt), "the observer asked for the poll that closes it");
    assert_eq!(focused(&rt), "filters");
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
fn an_app_shortcut_heard_inside_that_moves_focus_out_closes_it() {
    let mut rt = opened(Content::Full);
    typed(&mut rt, "j");
    settle(&mut rt);
    assert_eq!(focused(&rt), "after(ring)");
    assert!(!open(&rt), "Rune tells focus is no longer in the surface");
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
fn tab_from_a_raw_field_onto_an_app_keyed_control_inside_keeps_it_open() {
    let mut rt = opened(Content::RawField);
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "mail(ring)");
    assert!(open(&rt));
    plain(&mut rt, Key::Tab);
    settle(&mut rt);
    assert!(open(&rt), "focus is still in the surface");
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

/// The popover with its Resend button pressed from the keyboard.
fn resent(resent: Resent) -> Runtime<App> {
    let mut rt = opened(Content::Resend(resent));
    assert_eq!(focused(&rt), "filters/resend(ring)");
    space(&mut rt);
    assert!(rt.state.resent);
    settle(&mut rt);
    rt
}

#[test]
fn a_popover_whose_one_control_leaves_or_is_disabled_stays_open_with_focus_on_itself() {
    for left in [Resent::Replaced, Resent::Disabled] {
        let rt = resent(left);
        assert!(open(&rt), "{left:?}");
        assert_eq!(focused(&rt), "filters-popup(ring)", "{left:?}");
    }
}

/// The popover with focus on its surface: opened with no Tab stop, or its one control gone.
fn resting_on_itself(content: Content) -> Runtime<App> {
    let rt = match content {
        Content::Resend(left) => resent(left),
        content => opened(content),
    };
    assert_eq!(focused(&rt), "filters-popup(ring)");
    rt
}

#[test]
fn tab_from_a_popover_resting_on_itself_closes_it_and_moves_past_the_trigger() {
    for content in [Content::Empty, Content::Resend(Resent::Replaced)] {
        let mut rt = resting_on_itself(content);
        plain(&mut rt, Key::Tab);
        settle(&mut rt);
        assert!(!open(&rt));
        assert_eq!(focused(&rt), "after(ring)");
    }
}

#[test]
fn shift_tab_from_a_popover_resting_on_itself_goes_back_to_the_trigger_and_keeps_it_open() {
    for content in [Content::Empty, Content::Resend(Resent::Replaced)] {
        let mut rt = resting_on_itself(content);
        key(&mut rt, Key::Tab, SHIFT);
        settle(&mut rt);
        assert!(open(&rt));
        assert_eq!(focused(&rt), "filters(ring)");
    }
}

#[test]
fn tab_from_the_surface_of_a_popover_with_tab_stops_goes_to_its_first() {
    let mut rt = opened(Content::Full);
    focus(&mut rt, "filters-popup");
    assert_eq!(focused(&rt), "filters-popup(ring)");
    plain(&mut rt, Key::Tab);
    settle(&mut rt);
    assert!(open(&rt));
    assert_eq!(focused(&rt), "filters/ripe(ring)");
}

#[test]
fn a_tab_the_apps_surface_preview_takes_to_remove_the_one_control_keeps_it_open() {
    let mut rt = opened(Content::Resend(Resent::Replaced));
    assert_eq!(focused(&rt), "filters/resend(ring)");
    rt.state.tab_resends = true;
    plain(&mut rt, Key::Tab);
    settle(&mut rt);
    assert!(rt.state.resent);
    assert!(open(&rt), "the Tab never moved focus");
    assert_eq!(focused(&rt), "filters-popup(ring)");
}

#[test]
fn a_tab_rune_replays_after_a_key_sequence_runs_out_leaves_the_popover() {
    let mut rt = opened(Content::Resend(Resent::Replaced));
    let keymap = Keymap::new().chord_timeout(Duration::from_millis(150));
    rt.set_keymap(keymap.bind_when("tab x", "Resend", "resend.later"));
    plain(&mut rt, Key::Tab);
    assert!(rt.pending_key_sequence().is_some(), "Tab began `tab x`");
    assert_eq!(focused(&rt), "filters/resend(ring)");

    rt.frame(0.2);
    settle(&mut rt);
    assert!(rt.pending_key_sequence().is_none(), "the sequence ran out");
    assert!(!open(&rt), "Rune replayed the Tab past the last stop");
    assert_eq!(focused(&rt), "after(ring)");
}

#[test]
fn a_popover_that_keeps_a_second_control_stays_open_with_focus_on_it() {
    let mut rt = resent(Resent::ReplacedAboveDone);
    assert!(open(&rt));
    assert_eq!(focused(&rt), "filters/done(ring)");
    plain(&mut rt, Key::Tab);
    settle(&mut rt);
    assert!(!open(&rt), "Tab still leaves it");
    assert_eq!(focused(&rt), "after(ring)");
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

fn aimed(aim: Option<&'static str>) -> Runtime<App> {
    runtime(App {
        aiming: true,
        aim,
        ..App::default()
    })
}

#[test]
fn initial_focus_opens_on_its_target_and_tab_runs_as_without_it() {
    let mut rt = aimed(Some("apply"));
    open_by_keyboard(&mut rt);
    assert_eq!(focused(&rt), "apply(ring)");
    assert_eq!(rt.state.aims, 1);
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "name(ring)");
    key(&mut rt, Key::Tab, SHIFT);
    key(&mut rt, Key::Tab, SHIFT);
    assert_eq!(focused(&rt), "filters/ripe(ring)");
    key(&mut rt, Key::Tab, SHIFT);
    settle(&mut rt);
    assert_eq!(focused(&rt), "filters(ring)");
    assert!(open(&rt));

    plain(&mut rt, Key::Escape);
    assert!(!open(&rt));
    assert_eq!(rt.state.aims, 1, "asked only as it opens");
    click(&mut rt, "filters");
    settle(&mut rt);
    assert_eq!(focused(&rt), "apply", "a press opened it: no ring");
    assert_eq!(rt.state.aims, 2);
}

#[test]
fn initial_focus_without_a_target_opens_on_the_first_stop() {
    let mut rt = aimed(None);
    open_by_keyboard(&mut rt);
    assert_eq!(focused(&rt), "filters/ripe(ring)");
    assert_eq!(rt.state.aims, 1);
}

#[test]
fn initial_focus_lands_on_a_target_its_own_change_shows() {
    let mut rt = runtime(App {
        content: Content::Empty,
        aiming: true,
        aim: Some("filters/last"),
        aim_fills: true,
        ..App::default()
    });
    open_by_keyboard(&mut rt);
    assert_eq!(focused(&rt), "filters/last(ring)");
}

#[test]
fn dispatch_opens_on_initial_focus_too() {
    let mut rt = aimed(Some("apply"));
    focus(&mut rt, "before");
    rt.update(|s, tx| chosen(filters(false), s).dispatch(s, Input::Open(Opener::Programmatic), tx));
    settle(&mut rt);
    settle(&mut rt);
    assert!(open(&rt));
    assert_eq!(focused(&rt), "apply");
}

#[test]
fn a_modal_popover_opens_on_initial_focus_and_still_traps_tab() {
    let mut rt = runtime(App {
        modal: true,
        aiming: true,
        aim: Some("apply"),
        ..App::default()
    });
    open_by_keyboard(&mut rt);
    assert_eq!(focused(&rt), "apply(ring)");
    key(&mut rt, Key::Tab, SHIFT);
    assert_eq!(focused(&rt), "filters/ripe(ring)");
    key(&mut rt, Key::Tab, SHIFT);
    assert_eq!(focused(&rt), "filters/last(ring)");
}

#[test]
fn a_label_names_the_popover_in_place_of_its_trigger() {
    let mut rt = runtime(App {
        dialog_label: Some("Choose filters"),
        ..App::default()
    });
    open_by_keyboard(&mut rt);
    assert_eq!(node(&rt, "filters-popup")["name"], "Choose filters");
    assert_eq!(node(&rt, "filters")["name"], "Filters");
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
    for _ in 0..5 {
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

#[test]
fn escape_in_a_raw_field_of_a_popover_inside_a_dialog_closes_the_popover_only() {
    let mut rt = runtime(App {
        in_dialog: true,
        content: Content::RawField,
        ..App::default()
    });
    focus(&mut rt, "settings");
    plain(&mut rt, Key::Enter);
    open_by_keyboard(&mut rt);
    assert_eq!(focused(&rt), "filters/ripe(ring)");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "mail(ring)");

    plain(&mut rt, Key::Escape);
    settle(&mut rt);
    assert!(mounted(&rt, "settings-popup"), "the dialog under it stays");
    assert!(!open(&rt), "the popover took the Escape");
    assert_eq!(focused(&rt), "filters(ring)", "back on its trigger");

    plain(&mut rt, Key::Escape);
    assert!(
        !mounted(&rt, "settings-popup"),
        "the next Escape is the dialog's"
    );
}

mod trigger_moves_between_levels {
    use rune::{Cx, El, Env, Key, Runtime, Transition, col, text};
    use rune_ui_behaviors::{Dialog, Layer, Popover, Window, window};
    use ui_behaviors::Overlays;
    use ui_behaviors::popup::{CloseReason, Input, Opener};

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

mod widgets_inside_move_focus_inside {
    use rune::{Cx, El, Env, Key, Runtime, Transition, Tx, col, text};
    use rune_ui_behaviors::{
        Layer, MenuButton, Popover, Select as RuneSelect, Window, lens, window,
    };
    use ui_behaviors::menu::Invocation;
    use ui_behaviors::{Menu, Overlays, Select};

    use crate::common::drive::*;
    use crate::common::{Command, FRUIT, Fruit, Group, commands};

    const WINDOW: Window<App> = window!(App => overlays);

    struct App {
        overlays: Overlays,
        commands: Vec<Command>,
        edit: Menu<&'static str, Group>,
        fruits: Vec<Fruit>,
        fruit: Select<&'static str>,
        log: Vec<String>,
    }

    fn edit() -> MenuButton<App, Vec<Command>> {
        MenuButton::new("edit", WINDOW, lens!(App => commands, edit))
            .transition(Transition::none())
            .trigger(|_, t| text(t.name.to_owned()).size(100.0, 24.0))
            .surface(|_| col().w(160.0).padding(4.0))
            .item(|_, item| text(item.label.to_string()).h(24.0))
            .on_invoke(|s: &mut App, invocation, tx: &mut Tx| {
                let (Invocation::Action(key)
                | Invocation::Checkbox { key, .. }
                | Invocation::Radio { key, .. }) = invocation;
                s.log.push(key.to_owned());
                tx.focus("apply", true);
            })
    }

    fn fruit() -> RuneSelect<App, Vec<Fruit>> {
        RuneSelect::new("fruit", WINDOW, lens!(App => fruits, fruit))
            .transition(Transition::none())
            .trigger(|_, t| text(t.name.to_owned()).size(100.0, 24.0))
            .surface(|_| col().w(160.0).padding(4.0))
            .row(|_, row| text(row.label.to_string()).h(24.0))
            .on_change(|s: &mut App, value, tx: &mut Tx| {
                s.log.push(value.to_owned());
                tx.focus("apply", true);
            })
    }

    fn view(s: &App, cx: &mut Cx<App>) -> El {
        let mut layer = Layer::new(WINDOW, s);
        let popover = Popover::new("filters", WINDOW)
            .transition(Transition::none())
            .surface(|_| col().size(220.0, 140.0))
            .view(s, cx, "Filters", &mut layer, |s, cx, inner| {
                col()
                    .child(edit().view(s, cx, "Edit", inner))
                    .child(fruit().view(s, cx, "Fruit", inner))
                    .child(button("apply"))
            });
        let page = col()
            .child(button("before"))
            .child(popover)
            .child(button("after"));
        layer
            .mount(page)
            .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
    }

    fn opened() -> Runtime<App> {
        let app = App {
            overlays: Overlays::new(),
            commands: commands(),
            edit: Menu::new(),
            fruits: FRUIT.map(Fruit::from).into(),
            fruit: Select::new(Some("Banana")),
            log: Vec::new(),
        };
        let mut rt = Runtime::new(app, view, (480.0, 420.0), Env::default());
        rt.poll = Some(|s: &mut App, now, tx| WINDOW.poll(s, now, tx));
        rt.set_full_keyboard_access(true);
        rt.frame(0.0);
        focus(&mut rt, "filters");
        plain(&mut rt, Key::Enter);
        settle(&mut rt);
        assert!(mounted(&rt, "filters-popup"));
        rt
    }

    #[test]
    fn a_menu_item_whose_action_focuses_an_app_keyed_control_inside_keeps_it_open() {
        let mut rt = opened();
        focus(&mut rt, "edit");
        plain(&mut rt, Key::Down);
        settle(&mut rt);
        assert!(mounted(&rt, "edit-popup"));
        plain(&mut rt, Key::Enter);
        settle(&mut rt);
        assert_eq!(rt.state.log, ["Cut"]);
        assert_eq!(focused(&rt), "apply(ring)");
        assert!(mounted(&rt, "filters-popup"), "the menu heard the key");
    }

    #[test]
    fn a_pressed_menu_item_whose_action_focuses_inside_keeps_it_open() {
        let mut rt = opened();
        click(&mut rt, "edit");
        settle(&mut rt);
        assert!(mounted(&rt, "edit-popup"));
        click(&mut rt, "edit/row/Cut");
        settle(&mut rt);
        assert_eq!(rt.state.log, ["Cut"]);
        assert_eq!(focused(&rt), "apply(ring)");
        assert!(mounted(&rt, "filters-popup"), "the menu took the press");
    }

    #[test]
    fn a_select_choice_whose_change_focuses_an_app_keyed_control_inside_keeps_it_open() {
        let mut rt = opened();
        focus(&mut rt, "fruit");
        plain(&mut rt, Key::Down);
        settle(&mut rt);
        plain(&mut rt, Key::Down);
        plain(&mut rt, Key::Enter);
        settle(&mut rt);
        assert_eq!(rt.state.log.len(), 1);
        assert_eq!(focused(&rt), "apply(ring)");
        assert!(mounted(&rt, "filters-popup"), "the list heard the key");
    }
}

mod names_alike_inside_and_out {
    use rune::{Cx, El, Env, Runtime, Transition, col, el, text};
    use rune_ui_behaviors::{Layer, Popover, Window, window};
    use ui_behaviors::Overlays;

    use crate::common::drive::*;

    const WINDOW: Window<App> = window!(App => overlays);

    #[derive(Default)]
    struct App {
        overlays: Overlays,
        presses: Vec<&'static str>,
    }

    fn pressable(el: El, name: &'static str) -> El {
        el.on_press(move |s: &mut App| s.presses.push(name))
    }

    fn unkeyed(label: &'static str) -> El {
        let button = el()
            .role("button")
            .label(label)
            .focusable(true)
            .size(120.0, 24.0);
        pressable(button, label)
    }

    fn view(s: &App, cx: &mut Cx<App>) -> El {
        let mut layer = Layer::new(WINDOW, s);
        let popover = Popover::new("filters", WINDOW)
            .transition(Transition::none())
            .surface(|_| col().size(200.0, 120.0))
            .view(s, cx, "Filters", &mut layer, |_, _, inner| {
                col()
                    .child(button(&inner.key("ripe")))
                    .child(el().key("unkeyed-inside").child(unkeyed("inside")))
                    .child(
                        el().key("tools")
                            .child(pressable(button("close"), "close inside")),
                    )
            });
        let page = col()
            .child(button("before"))
            .child(popover)
            .child(button("after"))
            .child(el().key("far").size(100.0, 100.0))
            .child(
                el().key("footer")
                    .child(pressable(button("close"), "close on the page")),
            );
        layer
            .mount(page)
            .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
    }

    fn opened() -> Runtime<App> {
        let mut rt = Runtime::new(App::default(), view, (480.0, 420.0), Env::default());
        rt.poll = Some(|s: &mut App, now, tx| WINDOW.poll(s, now, tx));
        rt.set_full_keyboard_access(true);
        rt.frame(0.0);
        click(&mut rt, "filters");
        settle(&mut rt);
        assert!(open(&rt));
        rt
    }

    fn open(rt: &Runtime<App>) -> bool {
        mounted(rt, "filters-popup")
    }

    fn press_the_one_keyed_close_under(rt: &mut Runtime<App>, ancestor: &str) {
        let close = rt
            .elements()
            .into_iter()
            .find(|e| e.path.contains(ancestor) && e.key.as_deref() == Some("close"))
            .unwrap_or_else(|| panic!("no close under {ancestor}"));
        let [x, y, w, h] = close.rect;
        let (x, y) = (x + w / 2.0, y + h / 2.0);
        rt.pointer_move(x, y);
        rt.frame(FRAME);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        settle(rt);
    }

    #[test]
    fn focus_on_an_unkeyed_control_inside_keeps_the_popover_open() {
        let mut rt = opened();
        click(&mut rt, "unkeyed-inside");
        settle(&mut rt);
        assert_eq!(rt.state.presses, ["inside"]);
        assert!(
            open(&rt),
            "Rune tells focus is in the surface, keyed or not"
        );
    }

    #[test]
    fn a_page_control_keyed_like_one_inside_closes_the_popover() {
        let mut rt = opened();
        press_the_one_keyed_close_under(&mut rt, "filters-popup");
        assert!(open(&rt), "a press inside keeps it open");

        press_the_one_keyed_close_under(&mut rt, "footer");
        assert_eq!(rt.state.presses, ["close inside", "close on the page"]);
        assert!(
            !open(&rt),
            "both are named `close`, but Rune tells focus left the surface"
        );
    }
}

mod trigger_is_its_levels_first_stop {
    use rune::{Cx, El, Env, Key, Runtime, Transition, col, text};
    use rune_ui_behaviors::{Dialog, Layer, Popover, Window, window};
    use ui_behaviors::Overlays;

    use crate::common::drive::*;

    const WINDOW: Window<App> = window!(App => overlays);

    #[derive(Default)]
    struct App {
        overlays: Overlays,
        in_dialog: bool,
    }

    fn filters(s: &App, cx: &mut Cx<App>, layer: &mut Layer<App>) -> El {
        Popover::new("filters", WINDOW)
            .transition(Transition::none())
            .surface(|_| col().size(200.0, 80.0))
            .view(s, cx, "Filters", layer, |_, _, inner| {
                col()
                    .child(button(&inner.key("ripe")))
                    .child(button(&inner.key("last")))
            })
    }

    fn view(s: &App, cx: &mut Cx<App>) -> El {
        let mut layer = Layer::new(WINDOW, s);
        let first = if s.in_dialog {
            Dialog::new("settings", WINDOW)
                .transition(Transition::none())
                .surface(|_| col().size(240.0, 160.0))
                .view(s, cx, "Settings", &mut layer, |s, cx, inner| {
                    col()
                        .child(inner.title(text("Settings")))
                        .child(filters(s, cx, inner))
                        .child(button("d-mid"))
                        .child(button("d-end"))
                })
        } else {
            filters(s, cx, &mut layer)
        };
        let page = col().child(first).child(button("mid")).child(button("end"));
        layer
            .mount(page)
            .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
    }

    fn runtime(in_dialog: bool) -> Runtime<App> {
        let app = App {
            in_dialog,
            ..App::default()
        };
        let mut rt = Runtime::new(app, view, (480.0, 420.0), Env::default());
        rt.poll = Some(|s: &mut App, now, tx| WINDOW.poll(s, now, tx));
        rt.set_full_keyboard_access(true);
        rt.frame(0.0);
        if in_dialog {
            focus(&mut rt, "settings");
            plain(&mut rt, Key::Enter);
            assert_eq!(focused(&rt), "filters(ring)");
        }
        rt
    }

    fn shift_tab(rt: &mut Runtime<App>) {
        key(rt, Key::Tab, SHIFT);
        settle(rt);
    }

    fn assert_shift_tab_from_the_open_trigger_wraps_as_with_the_popover_closed(
        in_dialog: bool,
        wraps_to: &str,
    ) {
        let mut rt = runtime(in_dialog);
        focus(&mut rt, "filters");
        shift_tab(&mut rt);
        assert_eq!(focused(&rt), wraps_to, "with the popover closed");

        let mut rt = runtime(in_dialog);
        focus(&mut rt, "filters");
        plain(&mut rt, Key::Enter);
        settle(&mut rt);
        assert_eq!(focused(&rt), "filters/ripe(ring)");
        shift_tab(&mut rt);
        assert_eq!(focused(&rt), "filters(ring)");
        assert!(mounted(&rt, "filters-popup"));

        shift_tab(&mut rt);
        assert_eq!(focused(&rt), wraps_to, "with the popover open");
        assert!(!mounted(&rt, "filters-popup"), "focus left it backward");
        assert_eq!(in_dialog, mounted(&rt, "settings-popup"));
    }

    #[test]
    fn shift_tab_from_the_open_trigger_first_on_the_page_wraps_backward() {
        assert_shift_tab_from_the_open_trigger_wraps_as_with_the_popover_closed(false, "end(ring)");
    }

    #[test]
    fn shift_tab_from_the_open_trigger_first_in_a_dialog_wraps_backward_inside_it() {
        assert_shift_tab_from_the_open_trigger_wraps_as_with_the_popover_closed(
            true,
            "d-end(ring)",
        );
    }
}

mod another_poll_beside_the_windows {
    use rune::{Cx, El, Env, Key, Runtime, Transition, Tx, col};
    use rune_ui_behaviors::{Layer, Popover, Window, window};
    use ui_behaviors::Overlays;

    use crate::common::drive::*;

    const WINDOW: Window<App> = window!(App => overlays);

    #[derive(Default)]
    struct App {
        overlays: Overlays,
        other_poll_busy_until: f64,
        outside: usize,
    }

    fn view(s: &App, cx: &mut Cx<App>) -> El {
        let mut layer = Layer::new(WINDOW, s);
        let popover = Popover::new("filters", WINDOW)
            .transition(Transition::none())
            .surface(|_| col().size(200.0, 80.0))
            .view(s, cx, "Filters", &mut layer, |_, _, inner| {
                col().child(button(&inner.key("ripe")))
            });
        let outside = button("outside").on_press(|s: &mut App| s.outside += 1);
        let page = col()
            .child(outside)
            .child(button("before"))
            .child(popover)
            .child(button("after"));
        layer.mount(page).unwrap()
    }

    fn other_poll(s: &mut App, now: f64, _: &mut Tx) -> bool {
        now < s.other_poll_busy_until
    }

    fn short_circuit(s: &mut App, now: f64, tx: &mut Tx) -> bool {
        other_poll(s, now, tx) || WINDOW.poll(s, now, tx)
    }

    fn outside_press_while_the_other_poll_is_busy(
        poll: fn(&mut App, f64, &mut Tx) -> bool,
    ) -> Runtime<App> {
        let mut rt = Runtime::new(App::default(), view, (480.0, 420.0), Env::default());
        rt.poll = Some(poll);
        rt.set_full_keyboard_access(true);
        rt.frame(0.0);
        focus(&mut rt, "filters");
        plain(&mut rt, Key::Enter);
        settle(&mut rt);
        assert_eq!(focused(&rt), "filters/ripe(ring)");
        rt.update(|s, tx| s.other_poll_busy_until = tx.clock() + 1.0);
        click(&mut rt, "outside");
        for _ in 0..30 {
            rt.frame(FRAME);
        }
        rt
    }

    #[test]
    #[should_panic(expected = "the app's poll doesn't call Window::poll")]
    fn a_window_poll_skipped_by_a_short_circuit_is_reported_on_an_app_press() {
        outside_press_while_the_other_poll_is_busy(short_circuit);
    }

    #[test]
    fn poll_with_runs_the_windows_poll_while_another_poll_reports_changes() {
        let rt = outside_press_while_the_other_poll_is_busy(|s, now, tx| {
            WINDOW.poll_with(s, now, tx, &[&other_poll])
        });
        assert_eq!(rt.state.outside, 1);
        assert_eq!(focused(&rt), "outside");
        assert!(!mounted(&rt, "filters-popup"), "focus left it");
    }
}

/// A host that holds its clock across frames, as `frame(0.0)` does: each frame is still judged.
mod a_held_clock {
    use rune::{Cx, El, Env, Key, KeyEvent, Runtime, Transition, Tx, col, el, text};
    use rune_ui_behaviors::ui_behaviors::overlay::{Overlays, PopupId};
    use rune_ui_behaviors::ui_behaviors::popup::{Input, Opener};
    use rune_ui_behaviors::{Layer, Popover, window};

    #[derive(Default)]
    struct App {
        overlays: Overlays,
        runs: Vec<(f64, usize)>,
        host_work: usize,
        at_root: usize,
    }

    const WINDOW: rune_ui_behaviors::Window<App> = window!(App => overlays);
    const FRAME: f64 = 1.0 / 60.0;

    fn popover() -> Popover<App> {
        Popover::new("settings", WINDOW)
            .transition(Transition::none())
            .trigger(|_, t| text(t.name.to_owned()).size(100.0, 24.0))
            .surface(|_| col().size(160.0, 80.0))
    }

    fn view(s: &App, cx: &mut Cx<App>) -> El {
        let mut layer = Layer::new(WINDOW, s).on_key(|s: &mut App, _: &KeyEvent, _: &mut Tx| {
            s.at_root += 1;
            false
        });
        let popup = popover().view(s, cx, "Settings", &mut layer, |_, _, i| {
            el().key(i.key("input"))
                .role("button")
                .focusable(true)
                .size(40.0, 24.0)
        });
        let outside = el()
            .key("outside")
            .role("button")
            .label("Outside")
            .focusable(true)
            .size(80.0, 24.0)
            .on_key(|s: &mut App, ev: &KeyEvent, _: &mut Tx| {
                if ev.key != Key::Down {
                    return false;
                }
                s.host_work += 1;
                true
            });
        layer
            .mount(col().gap(50.0).child(popup).child(outside))
            .unwrap()
    }

    fn poll(s: &mut App, now: f64, tx: &mut Tx) -> bool {
        WINDOW.poll_with(
            s,
            now,
            tx,
            &[&|s, now, _| {
                s.runs.push((now, s.host_work));
                false
            }],
        )
    }

    fn focused(rt: &Runtime<App>) -> String {
        rt.elements()
            .into_iter()
            .find(|e| e.focused)
            .and_then(|e| e.key)
            .unwrap_or_default()
    }

    fn runtime() -> Runtime<App> {
        let mut rt = Runtime::new(App::default(), view, (500.0, 370.0), Env::default());
        rt.poll = Some(poll);
        rt.frame(FRAME);
        rt.frame(FRAME);
        rt
    }

    #[test]
    fn the_apps_poll_sees_each_frames_work_while_the_clock_holds() {
        let mut rt = runtime();
        rt.update(|_, tx| tx.focus("outside", true));
        rt.frame(FRAME);
        assert_eq!(focused(&rt), "outside");
        rt.state.runs.clear();
        rt.key(KeyEvent::from(Key::Down));
        rt.frame(0.0);
        assert_eq!(rt.state.host_work, 1);
        rt.frame(0.0);
        assert!(rt.state.runs.iter().any(|&(_, work)| work == 1));
    }

    #[test]
    fn a_frame_with_input_at_the_held_clock_is_judged_a_frame_late_and_counts_as_polled() {
        let mut rt = runtime();
        rt.update(|_, tx| tx.focus("outside", true));
        rt.frame(FRAME);
        rt.state.runs.clear();
        // The button passes Up on to the layer's root, which checks it against the poll.
        rt.key(KeyEvent::from(Key::Up));
        rt.key(KeyEvent::from(Key::Down));
        rt.frame(0.0);
        assert_eq!((rt.state.host_work, rt.state.at_root), (1, 1));
        assert_eq!(rt.state.runs, [], "the frame with the keys is not judged");
        assert!(
            !rt.state.overlays.poll_missing(),
            "and its mount found no poll missing"
        );
        rt.frame(0.0);
        assert_eq!(rt.state.runs.len(), 1, "the frame after it is");
        assert_eq!(rt.state.runs[0].1, 1, "and sees the work");
        assert!(!rt.state.overlays.poll_missing());
    }

    #[test]
    fn a_popover_closes_when_focus_leaves_while_the_clock_holds() {
        let mut rt = runtime();
        rt.update(|s, tx| {
            popover().dispatch(s, Input::Open(Opener::Programmatic), tx);
        });
        for _ in 0..6 {
            rt.frame(FRAME);
        }
        assert_eq!(focused(&rt), "settings/input");
        rt.update(|_, tx| tx.focus("outside", true));
        for _ in 0..3 {
            rt.frame(0.0);
        }
        let open = rt.state.overlays.is_open(PopupId("settings"));
        assert_eq!(focused(&rt), "outside");
        assert!(!open);
    }
}

/// A window's new `Overlays` judges its first poll, wherever an old one's polls left off.
mod a_new_window {
    use rune::{Cx, El, Env, Key, KeyEvent, Runtime, el};
    use rune_ui_behaviors::ui_behaviors::overlay::Overlays;
    use rune_ui_behaviors::{Layer, window};

    #[derive(Default)]
    struct App {
        overlays: Overlays,
        calls: Vec<f64>,
    }

    const WINDOW: rune_ui_behaviors::Window<App> = window!(App => overlays);
    const FRAME: f64 = 1.0 / 60.0;

    fn view(s: &App, _: &mut Cx<App>) -> El {
        Layer::new(WINDOW, s).mount(el().size(100.0, 40.0)).unwrap()
    }

    fn runtime() -> Runtime<App> {
        let mut rt = Runtime::new(App::default(), view, (200.0, 80.0), Env::default());
        rt.on_key = Some(|s, ev, tx| WINDOW.on_key(s, ev, tx));
        rt.poll = Some(|s, now, tx| {
            WINDOW.poll_with(
                s,
                now,
                tx,
                &[&|s, now, _| {
                    s.calls.push(now);
                    false
                }],
            )
        });
        rt
    }

    #[test]
    fn a_runtime_that_replaces_a_dropped_one_polls_its_first_input() {
        let mut slot = Some(runtime());
        let first = slot.as_mut().unwrap();
        first.frame(0.0);
        first.frame(FRAME);
        assert!(first.state.calls.contains(&FRAME));
        drop(slot.take());

        // The allocator may put its `Overlays` where the dropped one's was.
        slot = Some(runtime());
        let second = slot.as_mut().unwrap();
        second.key(KeyEvent::from(Key::Up));
        second.frame(FRAME);
        let second = &second.state;
        assert_eq!(
            (second.calls.len(), second.overlays.poll_missing()),
            (1, false)
        );
    }

    #[test]
    fn overlays_swapped_in_judge_their_first_poll_at_the_old_ones_clock() {
        let mut rt = runtime();
        rt.frame(0.0);
        rt.frame(FRAME);
        rt.state.overlays = Overlays::new();
        rt.state.calls.clear();
        rt.key(KeyEvent::from(Key::Up));
        rt.frame(0.0);
        assert_eq!(rt.state.calls, [FRAME]);
        assert!(!rt.state.overlays.poll_missing());
    }
}
