mod common;

use common::drive::*;
use common::{Command, FRUIT, Fruit, Group, commands};
use rune::{
    Cx, El, Env, Key, KeyEvent, Runtime, TextEdit, TextStyle, Transition, Tx, col, el, row, text,
    text_input,
};
use rune_ui_behaviors::{
    Dialog, Layer, MenuButton, Popover, Select as RuneSelect, Tooltip, Window, lens, window,
};
use ui_behaviors::{Menu, Overlays, Select};

const WINDOW: Window<App> = window!(App => overlays);

const DELAY: f64 = 0.6;
const WARM: f64 = 0.4;
const GRACE: f64 = 0.1;

struct App {
    overlays: Overlays,
    fruits: Vec<Fruit>,
    fruit: Select<&'static str>,
    commands: Vec<Command>,
    edit: Menu<&'static str, Group>,
    note: TextEdit,
    saves: usize,
    imports: usize,
}

fn tip(words: &'static str) -> Tooltip<App> {
    Tooltip::new(WINDOW)
        .transition(Transition::none())
        .content(move |_| col().size(140.0, 20.0).child(text(words)))
}

fn fruit() -> RuneSelect<App, Vec<Fruit>> {
    RuneSelect::new("fruit", WINDOW, lens!(App => fruits, fruit))
        .transition(Transition::none())
        .trigger(|_, t| text(t.name.to_owned()).size(100.0, 24.0))
        .tooltip(tip("Pick a fruit"))
}

fn edit() -> MenuButton<App, Vec<Command>> {
    MenuButton::new("edit", WINDOW, lens!(App => commands, edit))
        .transition(Transition::none())
        .trigger(|_, t| text(t.name.to_owned()).size(100.0, 24.0))
        .tooltip(tip("Edit commands"))
}

fn filters() -> Popover<App> {
    Popover::new("filters", WINDOW)
        .transition(Transition::none())
        .trigger(|_, t| text(t.name.to_owned()).size(100.0, 24.0))
        .surface(|_| col().size(120.0, 60.0))
        .tooltip(tip("Narrow the list"))
}

fn settings() -> Dialog<App> {
    Dialog::new("settings", WINDOW)
        .transition(Transition::none())
        .trigger(|_, t| text(t.name.to_owned()).size(100.0, 24.0))
        .surface(|_| col().size(240.0, 120.0))
        .tooltip(tip("App settings"))
}

fn trigger(label: &str) -> El {
    el().role("button")
        .label(label)
        .focusable(true)
        .size(100.0, 24.0)
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let mut layer = Layer::new(WINDOW, s);
    let save = tip("Saves the file").view(
        s,
        &mut layer,
        "save",
        trigger(&format!("Save {}", s.saves)),
        |s: &mut App, _| s.saves += 1,
    );
    let open = tip("Opens a file").view_without_press(s, &mut layer, "open", trigger("Open"));
    let import = tip("Imports a file").view(
        s,
        &mut layer,
        "import",
        trigger("Import"),
        |s: &mut App, _| s.imports += 1,
    );
    let fruit = fruit().view(s, cx, "Fruit", &mut layer);
    let edit = edit().view(s, cx, "Edit", &mut layer);
    let filters = filters().view(s, cx, "Filters", &mut layer, |_, _, inner| {
        col().child(button(&inner.key("ripe")))
    });
    let settings = settings().view(s, cx, "Settings", &mut layer, |s, _, inner| {
        let apply = tip("Applies them").view_without_press(s, inner, "apply", trigger("Apply"));
        col()
            .child(inner.title(text("Settings")))
            .child(button("first"))
            .child(el().size(100.0, 40.0))
            .child(apply)
    });
    let note = text_input(&s.note, TextStyle::new(14.0, 400.0))
        .key("note")
        .size(100.0, 24.0)
        .single_line()
        .on_edit(|s: &mut App| &mut s.note);
    let note = layer.field(note);
    let page = col()
        .child(el().size(100.0, 60.0))
        .child(
            row()
                .gap(20.0)
                .child(button("before").size(100.0, 24.0))
                .child(save)
                .child(open)
                .child(fruit),
        )
        .child(el().size(100.0, 60.0))
        .child(
            row()
                .gap(20.0)
                .child(edit)
                .child(filters)
                .child(settings)
                .child(note),
        )
        .child(el().size(100.0, 60.0))
        .child(import)
        .child(el().key("far").size(100.0, 24.0));
    layer
        .mount(page)
        .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
}

fn app() -> App {
    App {
        overlays: Overlays::new(),
        fruits: FRUIT.map(|(name, enabled)| Fruit { name, enabled }).into(),
        fruit: Select::new(Some("Banana")),
        commands: commands(),
        edit: Menu::new(),
        note: TextEdit::default(),
        saves: 0,
        imports: 0,
    }
}

fn runtime_without_poll() -> Runtime<App> {
    let mut rt = Runtime::new(app(), view, (640.0, 480.0), Env::default());
    rt.on_key = Some(|s: &mut App, ev: &KeyEvent, tx: &mut Tx| WINDOW.on_key(s, ev, tx));
    rt.set_full_keyboard_access(true);
    rt.frame(0.0);
    rt
}

fn runtime() -> Runtime<App> {
    let mut rt = runtime_without_poll();
    rt.poll = Some(|s: &mut App, now, tx| WINDOW.poll(s, now, tx));
    rt
}

fn wait(rt: &mut Runtime<App>, seconds: f64) {
    rt.frame(seconds);
    rt.frame(FRAME);
}

fn shown_by_hover(trigger: &str) -> Runtime<App> {
    let mut rt = runtime();
    hover(&mut rt, trigger);
    wait(&mut rt, DELAY);
    assert!(shows(&rt, trigger), "{trigger}");
    rt
}

fn shows(rt: &Runtime<App>, trigger: &str) -> bool {
    mounted(rt, &format!("{trigger}-tooltip"))
}

fn leave(rt: &mut Runtime<App>) {
    hover(rt, "far");
}

fn hover_gap(rt: &mut Runtime<App>, trigger: &str) {
    let (x, _) = center(rt, trigger);
    rt.pointer_move(x, rect(rt, trigger)[1] - 2.0);
    rt.frame(FRAME);
}

#[test]
fn it_shows_after_the_hover_delay_as_a_tooltip_that_describes_its_trigger() {
    let mut rt = runtime();
    assert!(node(&rt, "save")["description"].is_null());
    hover(&mut rt, "save");
    wait(&mut rt, DELAY - 0.1);
    assert!(!shows(&rt, "save"));
    wait(&mut rt, 0.1);
    let tooltip = node(&rt, "save-tooltip");
    assert_eq!(tooltip["role"], "tooltip");
    assert_eq!(tooltip["name"], "Saves the file");
    assert_eq!(node(&rt, "save")["description"], "Saves the file");

    let (trigger, tip) = (rect(&rt, "save"), rect(&rt, "save-tooltip"));
    assert_eq!(tip[1] + tip[3] + 4.0, trigger[1], "above its trigger");
}

#[test]
fn its_content_is_hoverable_across_the_gap() {
    let mut rt = shown_by_hover("save");
    hover_gap(&mut rt, "save");
    wait(&mut rt, GRACE / 2.0);
    assert!(shows(&rt, "save"));
    hover(&mut rt, "save-tooltip");
    wait(&mut rt, 2.0);
    assert!(shows(&rt, "save"), "the content holds it");

    hover(&mut rt, "save");
    wait(&mut rt, 2.0);
    assert!(shows(&rt, "save"), "and so does the trigger again");
}

#[test]
fn leaving_trigger_and_content_hides_it_when_the_grace_runs_out() {
    let mut rt = shown_by_hover("save");
    leave(&mut rt);
    wait(&mut rt, GRACE / 2.0);
    assert!(shows(&rt, "save"));
    wait(&mut rt, GRACE);
    assert!(!shows(&rt, "save"));
    assert!(node(&rt, "save")["description"].is_null());
}

#[test]
fn a_crossing_slower_than_the_grace_hides_it() {
    let mut rt = shown_by_hover("save");
    hover_gap(&mut rt, "save");
    wait(&mut rt, GRACE * 2.0);
    assert!(
        !shows(&rt, "save"),
        "the accepted cost of a time-only bridge"
    );
}

#[test]
fn a_warm_group_shows_the_next_tooltip_at_once_and_only_one_at_a_time() {
    let mut rt = shown_by_hover("save");
    hover(&mut rt, "open");
    rt.frame(FRAME);
    assert!(shows(&rt, "open") && !shows(&rt, "save"));

    leave(&mut rt);
    wait(&mut rt, GRACE);
    assert!(!shows(&rt, "open"));
    wait(&mut rt, WARM / 2.0);
    hover(&mut rt, "save");
    rt.frame(FRAME);
    assert!(shows(&rt, "save"), "still warm");

    leave(&mut rt);
    wait(&mut rt, GRACE + WARM);
    hover(&mut rt, "open");
    wait(&mut rt, DELAY - 0.1);
    assert!(!shows(&rt, "open"), "cooled: it waits again");
    wait(&mut rt, 0.1);
    assert!(shows(&rt, "open"));
}

#[test]
fn a_press_hides_it_and_holds_hover_off_until_the_pointer_leaves() {
    for trigger in ["save", "open", "filters"] {
        let mut rt = shown_by_hover(trigger);
        click(&mut rt, trigger);
        settle(&mut rt);
        assert!(!shows(&rt, trigger), "{trigger}");
        wait(&mut rt, DELAY * 2.0);
        assert!(!shows(&rt, trigger), "{trigger}: the pointer never left");

        leave(&mut rt);
        wait(&mut rt, 1.0);
        hover(&mut rt, trigger);
        wait(&mut rt, DELAY);
        assert!(
            shows(&rt, trigger),
            "{trigger}: after leaving and coming back"
        );
    }
}

#[test]
fn a_press_runs_the_apps_own_handler_too() {
    let mut rt = shown_by_hover("save");
    click(&mut rt, "save");
    assert_eq!(node(&rt, "save")["name"], "Save 1");
}

#[test]
fn keyboard_focus_shows_it_at_once_and_focus_leaving_hides_it() {
    let mut rt = runtime();
    focus(&mut rt, "before");
    plain(&mut rt, Key::Tab);
    assert_eq!(focused(&rt), "save(ring)");
    assert!(shows(&rt, "save"));
    plain(&mut rt, Key::Tab);
    assert!(!shows(&rt, "save") && shows(&rt, "open"));
    focus(&mut rt, "before");
    assert!(!shows(&rt, "open"));
}

#[test]
fn keyboard_focus_shows_it_in_a_window_that_rests_after_the_key() {
    let mut rt = runtime();
    focus(&mut rt, "before");
    resting_key(&mut rt, Key::Tab, rune::Mods::default());
    assert_eq!(focused(&rt), "save(ring)");
    assert!(
        shows(&rt, "save"),
        "the focus move asked for the poll that shows it"
    );
    resting_key(&mut rt, Key::Tab, rune::Mods::default());
    assert!(!shows(&rt, "save") && shows(&rt, "open"));
}

#[test]
fn a_key_press_on_a_focused_trigger_hides_its_tooltip() {
    let mut rt = runtime();
    focus(&mut rt, "save");
    assert!(shows(&rt, "save"));
    space(&mut rt);
    assert!(!shows(&rt, "save"));
    assert_eq!(node(&rt, "save")["name"], "Save 1");
}

#[test]
fn escape_hides_it_wherever_focus_is_and_leaves_focus_there() {
    let mut rt = runtime();
    focus(&mut rt, "save");
    plain(&mut rt, Key::Escape);
    assert!(!shows(&rt, "save"));
    assert_eq!(focused(&rt), "save(ring)");

    let mut rt = shown_by_hover("save");
    plain(&mut rt, Key::Escape);
    assert!(
        !shows(&rt, "save"),
        "nothing focused: through the app's on_key"
    );

    let mut rt = runtime();
    focus(&mut rt, "before");
    hover(&mut rt, "save");
    wait(&mut rt, DELAY);
    plain(&mut rt, Key::Escape);
    assert!(
        !shows(&rt, "save"),
        "focus elsewhere: through the layer's root"
    );
    assert_eq!(focused(&rt), "before(ring)");

    let mut rt = runtime();
    focus(&mut rt, "note");
    hover(&mut rt, "save");
    wait(&mut rt, DELAY);
    plain(&mut rt, Key::Escape);
    assert!(
        !shows(&rt, "save"),
        "focus in a field: through Layer::field"
    );
    assert_eq!(focused(&rt), "note(ring)");
}

#[test]
fn window_blur_hides_it() {
    let mut rt = shown_by_hover("save");
    rt.window_focus(true);
    rt.frame(FRAME);
    rt.window_focus(false);
    settle(&mut rt);
    assert!(!shows(&rt, "save"));
}

#[test]
fn every_library_trigger_takes_a_tooltip() {
    let cases = [
        ("fruit", "Pick a fruit"),
        ("edit", "Edit commands"),
        ("filters", "Narrow the list"),
        ("settings", "App settings"),
    ];
    for (trigger, words) in cases {
        let mut rt = shown_by_hover(trigger);
        assert_eq!(node(&rt, trigger)["description"], words);
        click(&mut rt, trigger);
        settle(&mut rt);
        assert!(!shows(&rt, trigger), "{trigger}: its press hides it");
        assert!(mounted(&rt, &format!("{trigger}-popup")), "and still opens");
    }
}

#[test]
fn a_tooltip_on_a_select_stays_off_after_a_press_opened_select_closes_under_the_pointer() {
    let mut rt = shown_by_hover("fruit");
    click(&mut rt, "fruit");
    assert!(mounted(&rt, "fruit-popup") && !shows(&rt, "fruit"));
    plain(&mut rt, Key::Escape);
    assert_eq!(focused(&rt), "fruit");
    wait(&mut rt, DELAY * 2.0);
    assert!(!shows(&rt, "fruit"), "the pointer never left the trigger");

    leave(&mut rt);
    wait(&mut rt, 1.0);
    hover(&mut rt, "fruit");
    wait(&mut rt, DELAY);
    assert!(shows(&rt, "fruit"));
}

#[test]
fn a_select_opened_from_the_keyboard_hides_the_tooltip_until_focus_comes_back() {
    let mut rt = runtime();
    focus(&mut rt, "fruit");
    assert!(shows(&rt, "fruit"));
    plain(&mut rt, Key::Down);
    assert!(mounted(&rt, "fruit-popup") && !shows(&rt, "fruit"));
    plain(&mut rt, Key::Escape);
    assert_eq!(focused(&rt), "fruit(ring)");
    assert!(shows(&rt, "fruit"), "keyboard focus arrived on it again");
}

fn in_dialog() -> Runtime<App> {
    let mut rt = runtime();
    focus(&mut rt, "settings");
    plain(&mut rt, Key::Enter);
    assert!(has(&rt, "settings-popup"));
    hover(&mut rt, "apply");
    wait(&mut rt, DELAY);
    assert!(shows(&rt, "apply"));
    rt
}

#[test]
fn a_tooltip_inside_a_dialog_is_placed_by_its_trigger_and_takes_the_first_escape() {
    let mut rt = in_dialog();
    let (trigger, tip) = (rect(&rt, "apply"), rect(&rt, "apply-tooltip"));
    assert_eq!(tip[1] + tip[3] + 4.0, trigger[1]);
    assert_eq!(node(&rt, "apply-tooltip")["role"], "tooltip");

    plain(&mut rt, Key::Escape);
    assert!(!shows(&rt, "apply") && has(&rt, "settings-popup"));
    plain(&mut rt, Key::Escape);
    assert!(!has(&rt, "settings-popup"));
}

#[test]
fn a_tooltip_inside_a_dialog_hides_when_the_dialog_closes() {
    let mut rt = in_dialog();
    click(&mut rt, "far");
    assert!(!has(&rt, "settings-popup") && !shows(&rt, "apply"));
    focus(&mut rt, "settings");
    plain(&mut rt, Key::Enter);
    assert!(has(&rt, "settings-popup") && !shows(&rt, "apply"));
}

#[test]
#[should_panic(expected = "the app's poll doesn't call Window::poll")]
fn an_app_with_only_tooltips_that_forgot_the_poll_is_stopped_at_the_next_mount() {
    let mut rt = runtime_without_poll();
    rt.frame(FRAME);
    hover(&mut rt, "save");
    rt.update(|s: &mut App, _| s.saves += 1);
    rt.frame(FRAME);
}

#[test]
fn a_second_press_on_a_raw_trigger_that_keeps_focus_hides_its_tooltip_again() {
    let mut rt = shown_by_hover("import");
    click(&mut rt, "import");
    settle(&mut rt);
    assert!(!shows(&rt, "import"), "the first press hides it");
    assert_eq!(focused(&rt), "import");

    leave(&mut rt);
    wait(&mut rt, 1.0);
    hover(&mut rt, "import");
    wait(&mut rt, DELAY);
    assert!(shows(&rt, "import"), "hover shows it again");
    click(&mut rt, "import");
    settle(&mut rt);
    assert_eq!(rt.state.imports, 2);
    assert!(
        !shows(&rt, "import"),
        "focus didn't move, the press still hides it"
    );
}

#[test]
fn space_on_a_focused_raw_trigger_hides_its_tooltip() {
    let mut rt = runtime();
    focus(&mut rt, "import");
    assert!(shows(&rt, "import"));
    space(&mut rt);
    settle(&mut rt);
    assert_eq!(rt.state.imports, 1);
    assert!(!shows(&rt, "import"));
}

mod on_a_popovers_first_stop {
    use rune::{Cx, El, Env, Runtime, Transition, col, text};
    use rune_ui_behaviors::{Layer, Popover, Tooltip, Window, window};
    use ui_behaviors::Overlays;

    use crate::common::drive::*;

    const WINDOW: Window<App> = window!(App => overlays);

    #[derive(Default)]
    struct App {
        overlays: Overlays,
    }

    fn view(s: &App, cx: &mut Cx<App>) -> El {
        let mut layer = Layer::new(WINDOW, s);
        let popover = Popover::new("filters", WINDOW)
            .transition(Transition::none())
            .surface(|_| col().size(200.0, 120.0).padding(30.0))
            .view(s, cx, "Filters", &mut layer, |s, _, inner| {
                let ripe = Tooltip::new(WINDOW)
                    .transition(Transition::none())
                    .content(|_| col().size(100.0, 20.0).child(text("Only ripe ones")))
                    .view_without_press(s, inner, "ripe", button("ripe"));
                col().child(ripe)
            });
        let page = col()
            .child(button("before"))
            .child(popover)
            .child(button("after"));
        layer
            .mount(page)
            .unwrap_or_else(|error| text(error.to_string()).key("mount-error"))
    }

    #[test]
    fn a_press_that_opens_the_popover_never_shows_its_first_stops_tooltip() {
        let mut rt = Runtime::new(App::default(), view, (480.0, 420.0), Env::default());
        rt.poll = Some(|s: &mut App, now, tx| WINDOW.poll(s, now, tx));
        rt.set_full_keyboard_access(true);
        rt.frame(0.0);
        hover(&mut rt, "filters");
        let (x, y) = center(&rt, "filters");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        let shown_in_frames: Vec<usize> = (0..8)
            .filter(|_| {
                rt.frame(FRAME);
                mounted(&rt, "ripe-tooltip")
            })
            .collect();
        assert_eq!(
            focused(&rt),
            "ripe",
            "focus is on the first stop, with no ring"
        );
        assert_eq!(shown_in_frames, [] as [usize; 0]);
    }
}

mod on_a_dialogs_first_stop {
    use rune::{Cx, El, Env, Key, Runtime, Transition, col, text};
    use rune_ui_behaviors::{Dialog, Layer, Popover, Tooltip, Window, window};
    use ui_behaviors::Overlays;

    use crate::common::drive::*;

    const WINDOW: Window<App> = window!(App => overlays);

    struct App {
        overlays: Overlays,
        help_has_tooltip: bool,
    }

    fn dialog() -> Dialog<App> {
        Dialog::new("dialog", WINDOW)
            .transition(Transition::none())
            .surface(|_| col().size(200.0, 100.0))
    }

    fn help(s: &App, cx: &mut Cx<App>, layer: &mut Layer<App>) -> El {
        let help = Popover::new("help", WINDOW).trigger(|_, _| button("help"));
        let help = if s.help_has_tooltip {
            help.tooltip(
                Tooltip::new(WINDOW)
                    .transition(Transition::none())
                    .content(|_| text("Help")),
            )
        } else {
            help
        };
        help.view(s, cx, "Help", layer, |_, _, _| col())
    }

    fn view(s: &App, cx: &mut Cx<App>) -> El {
        let mut layer = Layer::new(WINDOW, s);
        let open = dialog().view(s, cx, "Dialog", &mut layer, |s, cx, inner| {
            let help = help(s, cx, inner);
            col()
                .child(inner.title(text("Dialog")))
                .child(help)
                .child(button("done"))
        });
        layer.mount(col().child(open)).unwrap()
    }

    fn dialog_opened_from_the_keyboard() -> Runtime<App> {
        let app = App {
            overlays: Overlays::new(),
            help_has_tooltip: true,
        };
        let mut rt = Runtime::new(app, view, (400.0, 300.0), Env::default());
        rt.poll = Some(|s: &mut App, now, tx| WINDOW.poll(s, now, tx));
        rt.set_full_keyboard_access(true);
        rt.frame(0.0);
        focus(&mut rt, "dialog");
        plain(&mut rt, Key::Enter);
        rt
    }

    #[test]
    fn keyboard_focus_a_dialog_opens_on_shows_that_triggers_tooltip() {
        let mut rt = dialog_opened_from_the_keyboard();
        settle(&mut rt);
        assert_eq!(focused(&rt), "help(ring)");
        assert!(mounted(&rt, "help-tooltip"));
    }

    #[test]
    fn a_trigger_that_lost_its_tooltip_leaves_escape_to_the_dialog() {
        let mut rt = dialog_opened_from_the_keyboard();
        focus(&mut rt, "help");
        focus(&mut rt, "done");
        rt.update(|s, _| s.help_has_tooltip = false);
        settle(&mut rt);
        focus(&mut rt, "help");
        assert!(!mounted(&rt, "help-tooltip"));
        plain(&mut rt, Key::Escape);
        assert!(!mounted(&rt, "dialog-popup"), "Escape closed the dialog");
    }
}
