use rune::{
    Align, Cx, El, Env, Key, KeyEvent, Mods, Runtime, Side, TextEdit, TextStyle, Transition, Tx,
    col, el, text, text_input,
};

const FRAME: f64 = 1.0 / 60.0;

fn frame<S: 'static>(rt: &mut Runtime<S>) {
    rt.frame(FRAME);
}

fn key<S: 'static>(rt: &mut Runtime<S>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    rt.frame(FRAME);
}

fn shift_key<S: 'static>(rt: &mut Runtime<S>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods {
            shift: true,
            ..Mods::default()
        },
    });
    rt.frame(FRAME);
}

fn space<S: 'static>(rt: &mut Runtime<S>) {
    key(rt, Key::Text(" ".into()));
    frame(rt);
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
        .unwrap_or_else(|| panic!("no element keyed {key:?}"))
        .rect
}

fn center<S: 'static>(rt: &Runtime<S>, key: &str) -> (f32, f32) {
    let r = rect(rt, key);
    (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0)
}

fn click_at<S: 'static>(rt: &mut Runtime<S>, x: f32, y: f32) {
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(FRAME);
}

fn click<S: 'static>(rt: &mut Runtime<S>, key: &str) {
    let (x, y) = center(rt, key);
    click_at(rt, x, y);
}

fn ax_find<'a>(v: &'a rune::rune_json::Value, key: &str) -> Option<&'a rune::rune_json::Value> {
    if v["key"] == key {
        return Some(v);
    }
    v["children"]
        .as_array()?
        .iter()
        .find_map(|c| ax_find(c, key))
}

fn ax_keys<S: 'static>(rt: &Runtime<S>) -> Vec<String> {
    fn walk(v: &rune::rune_json::Value, out: &mut Vec<String>) {
        if let Some(key) = v["key"].as_str() {
            out.push(key.to_owned());
        }
        for child in v["children"].as_array().into_iter().flatten() {
            walk(child, out);
        }
    }
    let mut out = Vec::new();
    walk(&rt.accessibility_json(), &mut out);
    out
}

fn ax_field<S: 'static>(rt: &Runtime<S>, key: &str, field: &str) -> Option<rune::rune_json::Value> {
    ax_find(&rt.accessibility_json(), key).and_then(|node| node.get(field).cloned())
}

fn ax_role<S: 'static>(rt: &Runtime<S>, key: &str) -> Option<String> {
    ax_text(rt, key, "role")
}

fn ax_text<S: 'static>(rt: &Runtime<S>, key: &str, field: &str) -> Option<String> {
    ax_field(rt, key, field).and_then(|v| v.as_str().map(str::to_owned))
}

fn button(key: &str) -> El {
    el().key(key)
        .role("button")
        .label(key)
        .focusable(true)
        .size(80.0, 20.0)
}

mod inside {
    use super::*;

    #[derive(Debug, PartialEq)]
    struct Moved {
        to: Option<String>,
        ring: bool,
        over: bool,
        heard: bool,
    }

    #[derive(Default)]
    struct S {
        name: TextEdit,
        mail: TextEdit,
        over: bool,
        heard: bool,
        seen: Option<String>,
        moves: Vec<Moved>,
        polls: Vec<(f64, Option<String>)>,
        judged: Option<(f64, u64)>,
    }

    fn field(key: &str, edit: &TextEdit) -> El {
        text_input(edit, TextStyle::new(14.0, 400.0))
            .key(key)
            .size(120.0, 20.0)
            .single_line()
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let page = col()
            .key("page")
            .child(button("before"))
            .child(button("t"))
            .child(button("after"))
            .child(
                el().role("button")
                    .label("unkeyed")
                    .focusable(true)
                    .size(80.0, 20.0),
            );
        let pop = col()
            .key("pop")
            .role("dialog")
            .label("Pop")
            .absolute(200.0, 20.0)
            .transition(Transition::none())
            .on_key(|s: &mut S, _: &KeyEvent, _: &mut Tx| {
                s.heard = true;
                false
            })
            .on_hover_change(|s: &mut S, over: bool, _: &mut Tx| s.over = over)
            .child(button("apply"))
            .child(button("reset"))
            .child(
                field("name", &s.name)
                    .on_edit(|s: &mut S| &mut s.name)
                    .on_input_key(|s: &mut S, _: &KeyEvent, _: &mut Tx| {
                        s.heard = true;
                        false
                    }),
            )
            .child(field("mail", &s.mail).on_edit(|s: &mut S| &mut s.mail))
            .child(button("last"));
        el().key("root").w_full().h_full().child(page).child(pop)
    }

    fn poll(s: &mut S, now: f64, tx: &mut Tx) -> bool {
        let to = tx.focused().map(str::to_owned);
        s.polls.push((now, to.clone()));
        // The polls the library's polls judge: not one Rune runs again after a frame's
        // handlers, at the frame's clock, before their focus lands.
        let at = (now, rune::commit_generation());
        let follow_up = s.judged.is_some_and(|(clock, commits)| {
            clock == now && (commits == at.1 || tx.input_waiting())
        });
        if follow_up {
            return false;
        }
        s.judged = Some(at);
        if to != s.seen {
            s.moves.push(Moved {
                to: to.clone(),
                ring: tx.focus_visible(),
                over: s.over,
                heard: s.heard,
            });
            s.seen = to;
        }
        s.heard = false;
        false
    }

    fn app_key(_: &mut S, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let shortcut = ev.key == Key::Text("j".into());
        if shortcut {
            tx.focus("after", true);
        }
        shortcut
    }

    fn runtime(focus: &'static str) -> Runtime<S> {
        let mut rt = Runtime::new(S::default(), view, (500.0, 300.0), Env::default());
        rt.set_full_keyboard_access(true);
        rt.poll = Some(poll);
        rt.on_key = Some(app_key);
        rt.frame(0.0);
        rt.update(move |_, tx| tx.focus(focus, true));
        frame(&mut rt);
        frame(&mut rt);
        rt
    }

    fn rest_pointer_on(rt: &mut Runtime<S>, key: &str) {
        let (x, y) = center(rt, key);
        rt.pointer_move(x, y);
        frame(rt);
    }

    fn last(rt: &Runtime<S>) -> &Moved {
        rt.state.moves.last().unwrap()
    }

    fn moved(to: &str, ring: bool, over: bool, heard: bool) -> Moved {
        Moved {
            to: Some(to.to_owned()),
            ring,
            over,
            heard,
        }
    }

    #[test]
    fn a_press_on_an_app_keyed_button_inside_arrives_with_the_pointer_over_and_no_ring() {
        let mut rt = runtime("apply");
        rest_pointer_on(&mut rt, "reset");
        click(&mut rt, "reset");
        frame(&mut rt);
        assert_eq!(last(&rt), &moved("reset", false, true, false));
    }

    #[test]
    fn a_press_with_no_pointer_move_before_it_still_reports_the_pointer_over() {
        let mut rt = runtime("apply");
        click(&mut rt, "reset");
        frame(&mut rt);
        assert_eq!(last(&rt), &moved("reset", false, true, false));
    }

    #[test]
    fn a_press_on_a_text_field_inside_arrives_with_the_pointer_over_and_no_ring() {
        let mut rt = runtime("apply");
        rest_pointer_on(&mut rt, "name");
        click(&mut rt, "name");
        frame(&mut rt);
        assert_eq!(last(&rt), &moved("name", false, true, false));
    }

    #[test]
    fn tab_between_app_keyed_buttons_inside_is_heard_by_the_surface() {
        let mut rt = runtime("apply");
        key(&mut rt, Key::Tab);
        frame(&mut rt);
        assert_eq!(last(&rt), &moved("reset", true, false, true));
    }

    #[test]
    fn tab_out_of_a_text_field_is_heard_only_through_its_input_key_hook() {
        let mut rt = runtime("name");
        key(&mut rt, Key::Tab);
        frame(&mut rt);
        assert_eq!(last(&rt), &moved("mail", true, false, true));
        key(&mut rt, Key::Tab);
        frame(&mut rt);
        assert_eq!(last(&rt), &moved("last", true, false, false));
    }

    #[test]
    fn a_press_on_an_unkeyed_page_control_is_neither_heard_nor_over() {
        let mut rt = runtime("apply");
        let unkeyed = rect(&rt, "after");
        click_at(&mut rt, unkeyed[0] + 5.0, unkeyed[1] + unkeyed[3] + 5.0);
        frame(&mut rt);
        let Moved {
            to,
            ring,
            over,
            heard,
        } = last(&rt);
        assert!(
            to.as_deref().is_some_and(|key| key.starts_with('#')),
            "{to:?}"
        );
        assert_eq!((*ring, *over, *heard), (false, false, false));
    }

    #[test]
    fn an_app_shortcut_that_moves_focus_out_looks_like_a_key_heard_inside() {
        let mut rt = runtime("apply");
        rest_pointer_on(&mut rt, "reset");
        key(&mut rt, Key::Text("j".into()));
        frame(&mut rt);
        assert_eq!(last(&rt), &moved("after", true, true, true));
    }

    /// Rune runs `poll` again in a frame whose handler ran, at that frame's clock, before the
    /// focus the handler asked for lands. Rune `272a23c` ran it once a frame, at its start.
    #[test]
    fn rune_polls_again_after_a_handler_at_its_frames_clock_before_its_focus_lands() {
        let mut rt = runtime("apply");
        rt.state.polls.clear();
        key(&mut rt, Key::Text("j".into()));
        frame(&mut rt);
        let polls: Vec<_> = (rt.state.polls.iter())
            .map(|(now, to)| (*now, to.as_deref().unwrap_or_default()))
            .collect();
        let shortcut = polls[0].0;
        let next = shortcut + FRAME;
        assert_eq!(
            polls,
            [(shortcut, "apply"), (shortcut, "apply"), (next, "after")]
        );
    }

    #[test]
    fn keyboard_focus_moving_on_the_page_keeps_its_ring_while_the_pointer_rests_inside() {
        let mut rt = runtime("t");
        rest_pointer_on(&mut rt, "reset");
        shift_key(&mut rt, Key::Tab);
        frame(&mut rt);
        assert_eq!(last(&rt), &moved("before", true, true, false));
    }
}

mod focus_names {
    use super::*;

    #[derive(Default)]
    struct S {
        focused: Vec<Option<String>>,
    }

    fn unkeyed(label: &str) -> El {
        el().role("button")
            .label(label)
            .focusable(true)
            .size(80.0, 20.0)
    }

    fn view(_: &S, _: &mut Cx<S>) -> El {
        col()
            .key("root")
            .child(
                el().key("popup")
                    .child(unkeyed("unkeyed in the popup"))
                    .child(el().key("tools").child(button("close"))),
            )
            .child(
                el().key("page")
                    .child(unkeyed("unkeyed on the page"))
                    .child(el().key("footer").child(button("close"))),
            )
    }

    fn poll(s: &mut S, _: f64, tx: &mut Tx) -> bool {
        let focused = tx.focused().map(str::to_owned);
        if s.focused.last() != Some(&focused) {
            s.focused.push(focused);
        }
        false
    }

    fn press_under(rt: &mut Runtime<S>, parent: &str, leaf: impl Fn(&str) -> bool) {
        let target = rt
            .elements()
            .into_iter()
            .find(|e| e.path.contains(parent) && e.focusable && leaf(&e.path))
            .unwrap_or_else(|| panic!("nothing focusable under {parent}"));
        let [x, y, w, h] = target.rect;
        click_at(rt, x + w / 2.0, y + h / 2.0);
        frame(rt);
    }

    fn runtime() -> Runtime<S> {
        let mut rt = Runtime::new(S::default(), view, (400.0, 300.0), Env::default());
        rt.poll = Some(poll);
        rt.frame(0.0);
        rt
    }

    #[test]
    fn unkeyed_elements_under_different_parents_read_as_the_same_index() {
        let mut rt = runtime();
        press_under(&mut rt, "popup", |path| !path.contains("close"));
        press_under(&mut rt, "page", |path| !path.contains("close"));
        assert_eq!(
            rt.state.focused,
            [None, Some("#0".to_owned())],
            "poll saw one name and no move between the two"
        );
        assert!(focused(&rt).is_empty(), "the focused element has no key");
    }

    #[test]
    fn elements_sharing_a_leaf_key_under_different_parents_read_alike() {
        let mut rt = runtime();
        press_under(&mut rt, "tools", |_| true);
        press_under(&mut rt, "footer", |_| true);
        assert_eq!(rt.state.focused, [None, Some("close".to_owned())]);
        let on = rt.elements().into_iter().find(|e| e.focused).unwrap();
        assert!(on.path.contains("footer"), "{}", on.path);
    }
}

mod centered {
    use super::*;

    #[derive(Default)]
    struct S {
        open: bool,
        click_outside: bool,
        overlay: bool,
        dismissed: usize,
        under: usize,
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let page = col()
            .key("page")
            .child(button("t").on_press(|s: &mut S| s.open = true))
            .child(button("under").on_press(|s: &mut S| s.under += 1));
        let mut root = el()
            .key("root")
            .w_full()
            .h_full()
            .child(page.w_full().h_full());
        if !s.open {
            return root;
        }
        let dialog = col()
            .key("box")
            .role("dialog")
            .label("Box")
            .size(160.0, 100.0)
            .transition(Transition::none())
            .modal(s.click_outside, |s: &mut S| {
                s.dismissed += 1;
                s.open = false;
            })
            .child(button("ok"))
            .child(button("cancel"));
        root = root.child(
            el().key("frame")
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .center()
                .child(dialog),
        );
        if s.overlay {
            root = root.child(
                col()
                    .key("tip")
                    .transition(Transition::none())
                    .anchored("ok", Side::Right, Align::Start, 4.0)
                    .child(button("tip-a")),
            );
        }
        root
    }

    fn opened(click_outside: bool, overlay: bool) -> Runtime<S> {
        let state = S {
            click_outside,
            overlay,
            ..S::default()
        };
        let mut rt = Runtime::new(state, view, (400.0, 300.0), Env::default());
        rt.set_full_keyboard_access(true);
        rt.frame(0.0);
        key(&mut rt, Key::Tab);
        space(&mut rt);
        assert_eq!(focused(&rt), "ok(ring)");
        rt
    }

    #[test]
    fn the_frame_centers_the_box_in_the_window() {
        let rt = opened(true, false);
        assert_eq!(center(&rt, "box"), (200.0, 150.0));
        assert_eq!(rect(&rt, "frame"), [0.0, 0.0, 400.0, 300.0]);
    }

    #[test]
    fn a_press_on_the_frame_is_an_outside_press_that_reaches_nothing() {
        let mut rt = opened(true, false);
        click(&mut rt, "under");
        frame(&mut rt);
        assert_eq!((rt.state.dismissed, rt.state.under), (1, 0));
        assert!(!rt.state.open);
    }

    #[test]
    fn a_press_on_the_frame_of_a_box_that_ignores_outside_presses_does_nothing() {
        let mut rt = opened(false, false);
        click(&mut rt, "under");
        frame(&mut rt);
        assert_eq!((rt.state.dismissed, rt.state.under), (0, 0));
        assert!(rt.state.open);
        assert_eq!(focused(&rt), "ok");
    }

    #[test]
    fn a_press_inside_the_box_is_not_an_outside_press() {
        let mut rt = opened(true, false);
        click(&mut rt, "cancel");
        assert_eq!(rt.state.dismissed, 0);
        assert_eq!(focused(&rt), "cancel");
    }

    #[test]
    fn tab_is_trapped_in_the_box_and_the_frame_stays_out_of_the_tree() {
        let mut rt = opened(true, false);
        key(&mut rt, Key::Tab);
        assert_eq!(focused(&rt), "cancel(ring)");
        key(&mut rt, Key::Tab);
        assert_eq!(focused(&rt), "ok(ring)");
        let keys = ax_keys(&rt);
        assert!(keys.contains(&"box".to_owned()), "{keys:?}");
        assert!(!keys.contains(&"under".to_owned()), "{keys:?}");
    }

    #[test]
    fn an_overlay_after_the_frame_joins_the_box_and_is_positioned() {
        let mut rt = opened(true, true);
        let (ok, tip) = (rect(&rt, "ok"), rect(&rt, "tip"));
        assert_eq!((tip[0], tip[1]), (ok[0] + ok[2] + 4.0, ok[1]));
        key(&mut rt, Key::Tab);
        key(&mut rt, Key::Tab);
        assert_eq!(focused(&rt), "tip-a(ring)");
        click(&mut rt, "tip-a");
        assert_eq!(rt.state.dismissed, 0);
    }
}

mod clock {
    use std::time::Duration;

    use super::*;

    #[derive(Default)]
    struct S {
        polls: Vec<f64>,
        handlers: Vec<Ran>,
    }

    #[derive(Clone, Copy, Debug)]
    struct Ran {
        handler: &'static str,
        clock: f64,
        last_poll: Option<f64>,
    }

    fn record(s: &mut S, name: &'static str, tx: &Tx) {
        s.handlers.push(Ran {
            handler: name,
            clock: tx.clock(),
            last_poll: s.polls.last().copied(),
        });
    }

    fn view(_: &S, _: &mut Cx<S>) -> El {
        let t = button("t")
            .on_press(|s: &mut S, tx: &mut Tx| record(s, "press", tx))
            .on_key(|s: &mut S, _: &KeyEvent, tx: &mut Tx| {
                record(s, "key", tx);
                false
            })
            .on_hover_change(|s: &mut S, _: bool, tx: &mut Tx| record(s, "hover", tx))
            .on_layout_tx(|s: &mut S, _, tx: &mut Tx| record(s, "layout", tx));
        let slow = button("slow")
            .hover_delays(Duration::from_millis(300), Duration::ZERO)
            .on_hover_change(|s: &mut S, _: bool, tx: &mut Tx| record(s, "delayed hover", tx));
        col()
            .key("root")
            .w_full()
            .h_full()
            .on_window_focus(|s: &mut S, _: bool, tx: &mut Tx| record(s, "window focus", tx))
            .child(t)
            .child(slow)
    }

    fn poll(s: &mut S, now: f64, _: &mut Tx) -> bool {
        s.polls.push(now);
        false
    }

    #[test]
    fn every_handler_runs_on_the_clock_of_the_poll_before_it() {
        let mut rt = Runtime::new(S::default(), view, (400.0, 300.0), Env::default());
        rt.set_full_keyboard_access(true);
        rt.poll = Some(poll);
        rt.frame(0.0);
        frame(&mut rt);
        key(&mut rt, Key::Tab);
        key(&mut rt, Key::Text("x".into()));
        let (x, y) = center(&rt, "t");
        rt.pointer_move(x, y);
        frame(&mut rt);
        click(&mut rt, "t");
        rt.window_focus(true);
        frame(&mut rt);
        rt.window_focus(false);
        frame(&mut rt);
        rt.update(|s: &mut S, tx: &mut Tx| record(s, "update", tx));
        frame(&mut rt);
        let (x, y) = center(&rt, "slow");
        rt.pointer_move(x, y);
        rt.frame(2.0);

        let names: Vec<_> = rt.state.handlers.iter().map(|ran| ran.handler).collect();
        for name in [
            "layout",
            "key",
            "hover",
            "press",
            "window focus",
            "update",
            "delayed hover",
        ] {
            assert!(names.contains(&name), "{name} never ran: {names:?}");
        }
        for ran in &rt.state.handlers {
            assert_eq!(Some(ran.clock), ran.last_poll, "{:?}", rt.state.handlers);
        }
    }

    #[test]
    fn a_long_frame_polls_at_each_deadline_it_stops_at() {
        let mut rt = Runtime::new(S::default(), view, (400.0, 300.0), Env::default());
        rt.poll = Some(poll);
        rt.frame(0.0);
        let (x, y) = center(&rt, "slow");
        rt.pointer_move(x, y);
        rt.frame(2.0);
        let Ran {
            clock, last_poll, ..
        } = rt
            .state
            .handlers
            .iter()
            .find(|ran| ran.handler == "delayed hover")
            .copied()
            .unwrap();
        assert!((clock - 0.3).abs() < 1e-6, "{clock}");
        assert_eq!(last_poll, Some(clock));
    }

    /// The window's poll judges both polls, and `Window::poll_with` runs its others twice.
    #[test]
    fn a_window_that_gains_focus_before_its_first_commit_commits_between_two_polls() {
        #[derive(Default)]
        struct Log(Vec<(&'static str, f64, u64)>);
        fn view(_: &Log, _: &mut Cx<Log>) -> El {
            el().w_full()
                .h_full()
                .on_window_focus(|s: &mut Log, _: bool, tx: &mut Tx| {
                    s.0.push(("window focus", tx.clock(), rune::commit_generation()));
                })
        }
        let mut rt = Runtime::new(Log::default(), view, (400.0, 300.0), Env::default());
        rt.poll = Some(|s: &mut Log, now, _: &mut Tx| {
            s.0.push(("poll", now, rune::commit_generation()));
            false
        });
        rt.window_focus(true);
        frame(&mut rt);
        let log = &rt.state.0;
        let [
            ("poll", first, before),
            ("window focus", _, during),
            ("poll", second, after),
        ] = log[..]
        else {
            panic!("a poll, the handler, a poll: {log:?}");
        };
        assert_eq!(first, second, "at one clock: {log:?}");
        assert!(
            before < during && during == after,
            "a commit before the handler: {log:?}"
        );
    }
}

mod layout {
    use super::*;

    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    enum Stage {
        #[default]
        Page,
        PageShifted,
        Level,
        OtherLevelSameRect,
    }

    #[derive(Default)]
    struct S {
        stage: Stage,
        reports: Vec<Report>,
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    struct Report {
        built_in: Stage,
        rect: [f32; 4],
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let built_in = s.stage;
        let t =
            button("t").on_layout(move |s: &mut S, rect| s.reports.push(Report { built_in, rect }));
        let root = el().key("root").w_full().h_full();
        let level = |key: &str, t: El| el().key(key).absolute(200.0, 100.0).child(t);
        match s.stage {
            Stage::Page => root.child(col().key("page").child(button("a")).child(t)),
            Stage::PageShifted => root.child(
                col()
                    .key("page")
                    .child(el().size(80.0, 40.0))
                    .child(button("a"))
                    .child(t),
            ),
            Stage::Level => root
                .child(col().key("page").child(button("a")))
                .child(level("level", t)),
            Stage::OtherLevelSameRect => root
                .child(col().key("page").child(button("a")))
                .child(level("other", t)),
        }
    }

    fn at(rt: &mut Runtime<S>, stage: Stage) {
        rt.update(move |s: &mut S, _| s.stage = stage);
        for _ in 0..4 {
            frame(rt);
        }
    }

    #[test]
    fn on_layout_reports_once_at_mount_then_on_each_move_through_the_latest_handler() {
        let mut rt = Runtime::new(S::default(), view, (400.0, 300.0), Env::default());
        rt.frame(0.0);
        for _ in 0..5 {
            frame(&mut rt);
        }
        let report = |built_in, rect| Report { built_in, rect };
        assert_eq!(
            rt.state.reports,
            [report(Stage::Page, [0.0, 20.0, 80.0, 20.0])]
        );
        at(&mut rt, Stage::PageShifted);
        assert_eq!(
            rt.state.reports[1..],
            [report(Stage::PageShifted, [0.0, 60.0, 80.0, 20.0])]
        );
        at(&mut rt, Stage::Level);
        assert_eq!(
            rt.state.reports[2..],
            [report(Stage::Level, [200.0, 100.0, 80.0, 20.0])]
        );
    }

    #[test]
    fn a_trigger_that_changes_parent_reports_again_even_at_the_same_rect() {
        let mut rt = Runtime::new(S::default(), view, (400.0, 300.0), Env::default());
        rt.frame(0.0);
        at(&mut rt, Stage::Level);
        let before = rt.state.reports.len();
        at(&mut rt, Stage::OtherLevelSameRect);
        assert_eq!(
            rt.state.reports[before..],
            [Report {
                built_in: Stage::OtherLevelSameRect,
                rect: [200.0, 100.0, 80.0, 20.0],
            }]
        );
    }
}

/// Why [`rune_ui_behaviors::Layer`] mounts its popups through one raised portal owner, not each
/// raised. Once Rune stacks by tree order here, it can raise them again.
mod stacking_by_slot {
    use super::*;

    #[derive(Clone, Copy, Default, PartialEq)]
    struct S {
        raised: bool,
        /// Built before `under`, so its slot is lower, and gone when `over` mounts.
        first: bool,
        over: bool,
        dismissed: Option<&'static str>,
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let square = |key: &'static str| {
            let square = el().key(key).absolute(0.0, 0.0).size(50.0, 50.0);
            let square = square.transition(Transition::none());
            match s.raised {
                true => square.raise(),
                false => square.modal(false, move |s: &mut S| s.dismissed = Some(key)),
            }
        };
        let first = el().key("first").size(10.0, 10.0);
        el().key("root")
            .w_full()
            .h_full()
            .children(s.first.then(|| first.transition(Transition::none())))
            .child(square("under"))
            .children(s.over.then(|| square("over")))
    }

    fn over_in_the_first_slot(raised: bool) -> Runtime<S> {
        let s = S {
            raised,
            first: true,
            ..S::default()
        };
        let mut rt = Runtime::new(s, view, (200.0, 200.0), Env::default());
        frame(&mut rt);
        rt.update(|s: &mut S, _| s.first = false);
        frame(&mut rt);
        rt.update(|s: &mut S, _| s.over = true);
        frame(&mut rt);
        rt
    }

    #[test]
    fn a_raised_element_in_a_reused_slot_draws_under_an_earlier_sibling() {
        let rt = over_in_the_first_slot(true);
        let top = rt.element_at(10.0, 10.0);
        assert_eq!(top.as_ref().and_then(|e| e.key()), Some("under"));
    }

    #[test]
    fn a_modal_in_a_reused_slot_is_not_the_top_one_when_paint_order_is_tree_order() {
        let mut rt = over_in_the_first_slot(false);
        let top = rt.element_at(10.0, 10.0);
        assert_eq!(top.as_ref().and_then(|e| e.key()), Some("over"));
        key(&mut rt, Key::Escape);
        assert_eq!(rt.state.dismissed, Some("under"));
    }
}

mod layout_sentinel {
    use super::*;

    #[derive(Default)]
    struct S {
        table: u8,
        other: u8,
        reports: Vec<Report>,
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    struct Report {
        table_built: u8,
        clock: f64,
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let table = s.table;
        let sentinel = el()
            .key(format!("sentinel/{table}"))
            .size(0.0, 0.0)
            .a11y_hidden()
            .transition(Transition::none())
            .on_layout_tx(move |s: &mut S, _, tx: &mut Tx| {
                s.reports.push(Report {
                    table_built: table,
                    clock: tx.clock(),
                });
                tx.live_only();
            });
        el().key("root")
            .w_full()
            .h_full()
            .child(col().child(button("a")).child(text(s.other.to_string())))
            .child(sentinel)
    }

    fn runtime() -> Runtime<S> {
        let mut rt = Runtime::new(S::default(), view, (400.0, 300.0), Env::default());
        rt.frame(0.0);
        rt
    }

    fn tables(rt: &Runtime<S>) -> Vec<u8> {
        rt.state.reports.iter().map(|r| r.table_built).collect()
    }

    #[test]
    fn on_layout_fires_once_for_a_freshly_keyed_zero_size_element() {
        let mut rt = runtime();
        for _ in 0..3 {
            frame(&mut rt);
        }
        assert_eq!(tables(&rt), [0]);
        assert!(!ax_keys(&rt).iter().any(|key| key == "sentinel/0"));
    }

    #[test]
    fn a_changed_key_remounts_and_reports_a_frame_later_through_the_latest_handler() {
        let mut rt = runtime();
        frame(&mut rt);
        rt.update(|s: &mut S, _| s.table = 1);
        frame(&mut rt);
        assert_eq!(
            tables(&rt),
            [0],
            "the frame that mounts it only queues the report"
        );
        frame(&mut rt);
        assert_eq!(tables(&rt), [0, 1]);
        assert!(
            rt.elements()
                .iter()
                .all(|e| e.key.as_deref() != Some("sentinel/0")),
            "with no transition the old one is gone at once"
        );

        rt.update(|s: &mut S, _| s.table = 0);
        frame(&mut rt);
        frame(&mut rt);
        assert_eq!(tables(&rt), [0, 1, 0], "a key seen before is fresh again");
    }

    #[test]
    fn an_unchanged_key_reports_nothing_when_the_view_runs_again() {
        let mut rt = runtime();
        rt.update(|s: &mut S, _| s.other = 1);
        for _ in 0..3 {
            frame(&mut rt);
        }
        assert_eq!(tables(&rt), [0]);
    }
}

/// What a flow popup's end edge stop is given as its content's controls leave, and which keys its
/// surface hears first.
mod last_control {
    use super::*;

    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    enum Control {
        #[default]
        Button,
        Disabled,
        Gone,
        OneLine,
        MultiLine,
    }

    #[derive(Default)]
    struct S {
        control: Control,
        edit: TextEdit,
        /// The focused element as each hook of the surface heard Tab.
        previewed: Vec<String>,
        heard: Vec<String>,
    }

    fn edge(key: &str) -> El {
        el().key(key).focusable(true).size(1.0, 1.0).a11y_hidden()
    }

    fn on_tab(into: fn(&mut S) -> &mut Vec<String>) -> impl Fn(&mut S, &KeyEvent, &mut Tx) -> bool {
        move |s, ev, tx| {
            if ev.key == Key::Tab {
                into(s).push(tx.focused().unwrap_or_default().to_owned());
            }
            false
        }
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let field = || {
            text_input(&s.edit, TextStyle::new(14.0, 400.0))
                .on_edit(|s: &mut S| &mut s.edit)
                .key("x")
                .size(120.0, 40.0)
        };
        let control = match s.control {
            Control::Button => button("x"),
            Control::Disabled => button("x").disabled(true),
            Control::Gone => text("Sent"),
            Control::OneLine => field().single_line(),
            Control::MultiLine => field(),
        };
        let pop = col()
            .key("pop")
            .role("dialog")
            .label("Pop")
            .focusable(true)
            .tab_index(-1)
            .focus_return("t")
            .on_key_preview(on_tab(|s| &mut s.previewed))
            .on_key(on_tab(|s| &mut s.heard))
            .child(edge("pop/edge-start"))
            .child(col().child(control))
            .child(edge("pop/edge-end"));
        (col().key("root").w_full().h_full())
            .child(button("before"))
            .child(button("t"))
            .child(button("after"))
            .child(pop)
    }

    fn on_control(control: Control) -> Runtime<S> {
        let state = S {
            control,
            ..S::default()
        };
        let mut rt = Runtime::new(state, view, (400.0, 300.0), Env::default());
        rt.set_full_keyboard_access(true);
        rt.frame(0.0);
        rt.update(|_, tx| tx.focus("x", true));
        frame(&mut rt);
        assert_eq!(focused(&rt), "x(ring)");
        rt
    }

    #[test]
    fn focus_on_the_only_control_goes_to_the_end_edge_as_the_control_leaves_or_is_disabled() {
        for becomes in [Control::Gone, Control::Disabled] {
            let mut rt = on_control(Control::Button);
            rt.update(move |s, _| s.control = becomes);
            frame(&mut rt);
            frame(&mut rt);
            assert_eq!(focused(&rt), "pop/edge-end(ring)", "{becomes:?}");
        }
    }

    #[test]
    fn a_surfaces_on_key_hears_tab_from_a_button_and_never_from_a_text_field() {
        for (control, heard) in [
            (Control::Button, vec!["x"]),
            (Control::OneLine, vec![]),
            (Control::MultiLine, vec![]),
        ] {
            let mut rt = on_control(control);
            key(&mut rt, Key::Tab);
            assert_eq!(rt.state.heard, heard, "{control:?}");
            assert_eq!(focused(&rt), "pop/edge-end(ring)", "{control:?}");
        }
    }

    #[test]
    fn a_surfaces_on_key_preview_hears_tab_from_every_control_before_focus_moves() {
        for control in [Control::Button, Control::OneLine, Control::MultiLine] {
            let mut rt = on_control(control);
            key(&mut rt, Key::Tab);
            assert_eq!(rt.state.previewed, ["x"], "{control:?}");
            shift_key(&mut rt, Key::Tab);
            assert_eq!(rt.state.previewed, ["x", "pop/edge-end"], "{control:?}");
        }
    }
}

mod edges {
    use super::*;

    #[derive(Default)]
    struct S {
        replay: bool,
        drop_ring: bool,
        /// Sends the replayed Tab once per edge, as the library's `Flow::TabInFlight` does.
        once: bool,
        tabs_sent: usize,
    }

    fn edge(key: &str) -> El {
        el().key(key).focusable(true).size(1.0, 1.0).a11y_hidden()
    }

    fn view(_: &S, _: &mut Cx<S>) -> El {
        col()
            .key("root")
            .w_full()
            .h_full()
            .child(button("t"))
            .child(button("after"))
            .child(
                col()
                    .key("pop")
                    .child(edge("pop/edge-start"))
                    .child(button("pop/x"))
                    .child(edge("pop/edge-end")),
            )
    }

    fn poll(s: &mut S, _: f64, tx: &mut Tx) -> bool {
        if !s.replay {
            return false;
        }
        match tx.focused() {
            Some("pop/edge-start") if !(s.once && s.tabs_sent > 0) => {
                s.tabs_sent += 1;
                tx.send_key(KeyEvent {
                    key: Key::Tab,
                    mods: Mods::default(),
                })
            }
            Some("pop/edge-end") => tx.focus("t", true),
            Some("pop/x") if s.drop_ring && tx.focus_visible() => tx.focus("pop/x", false),
            _ => {}
        }
        false
    }

    fn runtime(replay: bool) -> Runtime<S> {
        let state = S {
            replay,
            once: true,
            ..S::default()
        };
        let mut rt = Runtime::new(state, view, (400.0, 300.0), Env::default());
        rt.set_full_keyboard_access(true);
        rt.poll = Some(poll);
        rt.frame(0.0);
        rt
    }

    #[test]
    fn a_hidden_edge_stop_takes_tab_and_stays_out_of_the_tree() {
        let mut rt = runtime(false);
        rt.update(|_, tx| tx.focus("after", true));
        frame(&mut rt);
        key(&mut rt, Key::Tab);
        assert_eq!(focused(&rt), "pop/edge-start(ring)");
        let tree = rt.accessibility_json().to_string();
        assert!(!tree.contains("pop/edge-start"), "{tree}");
    }

    #[test]
    fn poll_replays_tab_from_an_edge_stop_onto_the_next_stop() {
        let mut rt = runtime(true);
        rt.update(|_, tx| tx.focus("pop/edge-start", true));
        for _ in 0..3 {
            frame(&mut rt);
        }
        assert_eq!(focused(&rt), "pop/x(ring)");
    }

    #[test]
    fn a_replayed_tab_shows_the_ring_even_after_focus_arrived_without_one() {
        let mut rt = runtime(true);
        rt.update(|_, tx| tx.focus("pop/edge-start", false));
        for _ in 0..3 {
            frame(&mut rt);
        }
        assert_eq!(focused(&rt), "pop/x(ring)");
    }

    /// A key sent from `poll` moves focus in that frame, before the next `poll`, so that
    /// `poll` sees the next stop. One that doesn't remember it sent the Tab sends no second.
    /// Rune `272a23c` moved focus only after the next `poll`, which still saw the edge stop.
    #[test]
    fn a_tab_sent_from_poll_moves_focus_before_the_next_poll() {
        let mut rt = runtime(true);
        rt.state.once = false;
        rt.update(|_, tx| tx.focus("pop/edge-start", true));
        for _ in 0..6 {
            frame(&mut rt);
        }
        assert_eq!(rt.state.tabs_sent, 1);
        assert_eq!(focused(&rt), "pop/x(ring)");
    }

    #[test]
    fn poll_can_drop_the_ring_by_focusing_the_focused_element_again() {
        let mut rt = runtime(true);
        rt.state.drop_ring = true;
        rt.update(|_, tx| tx.focus("pop/edge-start", false));
        for _ in 0..4 {
            frame(&mut rt);
        }
        assert_eq!(focused(&rt), "pop/x");
    }

    #[test]
    fn poll_can_move_focus_itself() {
        let mut rt = runtime(true);
        rt.update(|_, tx| tx.focus("pop/x", true));
        frame(&mut rt);
        key(&mut rt, Key::Tab);
        for _ in 0..3 {
            frame(&mut rt);
        }
        assert_eq!(focused(&rt), "t(ring)");
    }
}

mod ring {
    use super::*;

    #[derive(Default)]
    struct S {
        seen: Vec<(Option<String>, bool)>,
        hover: Vec<bool>,
        presses: usize,
    }

    fn view(_: &S, _: &mut Cx<S>) -> El {
        col()
            .key("root")
            .w_full()
            .h_full()
            .child(button("a"))
            .child(
                button("t")
                    .on_hover_change(|s: &mut S, inside: bool, _: &mut Tx| s.hover.push(inside)),
            )
            .child(
                el().key("preserved")
                    .size(80.0, 20.0)
                    .preserve_focus_on_press(true)
                    .on_press(|s: &mut S| s.presses += 1),
            )
    }

    fn poll(s: &mut S, _: f64, tx: &mut Tx) -> bool {
        let now = (tx.focused().map(str::to_owned), tx.focus_visible());
        if s.seen.last() != Some(&now) {
            s.seen.push(now);
        }
        false
    }

    fn runtime() -> Runtime<S> {
        let mut rt = Runtime::new(S::default(), view, (400.0, 300.0), Env::default());
        rt.set_full_keyboard_access(true);
        rt.poll = Some(poll);
        rt.frame(0.0);
        rt
    }

    fn seen(rt: &Runtime<S>) -> (Option<&str>, bool) {
        let (key, ring) = rt.state.seen.last().unwrap();
        (key.as_deref(), *ring)
    }

    #[test]
    fn poll_reads_the_ring_after_tab_and_none_after_a_press() {
        let mut rt = runtime();
        key(&mut rt, Key::Tab);
        key(&mut rt, Key::Tab);
        frame(&mut rt);
        assert_eq!(seen(&rt), (Some("t"), true));
        click(&mut rt, "a");
        frame(&mut rt);
        assert_eq!(seen(&rt), (Some("a"), false));
    }

    #[test]
    fn a_press_on_the_element_that_holds_keyboard_focus_drops_its_ring() {
        let mut rt = runtime();
        key(&mut rt, Key::Tab);
        key(&mut rt, Key::Tab);
        frame(&mut rt);
        assert_eq!(seen(&rt), (Some("t"), true));
        click(&mut rt, "t");
        frame(&mut rt);
        assert_eq!(seen(&rt), (Some("t"), false));
    }

    #[test]
    fn a_press_on_a_control_that_preserves_focus_keeps_the_focused_key_and_drops_the_ring() {
        let mut rt = runtime();
        rt.update(|_, tx| tx.focus("t", true));
        frame(&mut rt);
        frame(&mut rt);
        assert_eq!(seen(&rt), (Some("t"), true));
        click(&mut rt, "preserved");
        frame(&mut rt);
        assert_eq!(rt.state.presses, 1);
        assert_eq!(seen(&rt), (Some("t"), false));
    }

    #[test]
    fn a_press_does_not_end_the_hover_on_the_pressed_element() {
        let mut rt = runtime();
        let (x, y) = center(&rt, "t");
        rt.pointer_move(x, y);
        frame(&mut rt);
        rt.pointer_down(x, y);
        frame(&mut rt);
        rt.pointer_up(x, y);
        frame(&mut rt);
        frame(&mut rt);
        assert_eq!(rt.state.hover, vec![true]);
    }
}

mod flow_tab {
    use super::*;

    #[derive(Default)]
    struct S {
        open: bool,
    }

    fn replay_tab(tx: &mut Tx, backward: bool) {
        tx.send_key(KeyEvent {
            key: Key::Tab,
            mods: Mods {
                shift: backward,
                ..Mods::default()
            },
        });
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let trigger = button("trigger")
            .on_press(|s: &mut S, tx: &mut Tx| {
                s.open = true;
                tx.focus_when_shown("first", true);
            })
            .on_key(|s: &mut S, ev, tx| {
                if !s.open || ev.key != Key::Tab {
                    return false;
                }
                if ev.mods.shift {
                    s.open = false;
                    tx.return_focus("trigger", true);
                    replay_tab(tx, true);
                } else {
                    tx.focus("first", true);
                }
                true
            });
        let root = col()
            .w_full()
            .h_full()
            .child(button("before"))
            .child(trigger)
            .child(button("after"));
        if !s.open {
            return root;
        }
        root.child(
            col()
                .key("surface")
                .role("dialog")
                .absolute(180.0, 40.0)
                .focus_return("trigger")
                .transition(Transition::none())
                .child(button("first"))
                .child(button("last"))
                .on_key(|s: &mut S, ev, tx| {
                    if ev.key != Key::Tab {
                        return false;
                    }
                    if ev.mods.shift && tx.focused() == Some("first") {
                        tx.focus("trigger", true);
                        return true;
                    }
                    if !ev.mods.shift && tx.focused() == Some("last") {
                        s.open = false;
                        tx.return_focus("trigger", true);
                        replay_tab(tx, false);
                        return true;
                    }
                    false
                }),
        )
    }

    #[test]
    fn return_focus_then_a_replayed_tab_continues_from_the_trigger_both_ways() {
        let mut rt = Runtime::new(S::default(), view, (400.0, 300.0), Env::default());
        rt.frame(0.0);
        key(&mut rt, Key::Tab);
        key(&mut rt, Key::Tab);
        space(&mut rt);
        assert_eq!(focused(&rt), "first(ring)");
        shift_key(&mut rt, Key::Tab);
        frame(&mut rt);
        assert!(rt.state.open);
        assert_eq!(focused(&rt), "trigger(ring)");
        key(&mut rt, Key::Tab);
        frame(&mut rt);
        assert_eq!(focused(&rt), "first(ring)");
        key(&mut rt, Key::Tab);
        assert_eq!(focused(&rt), "last(ring)");
        key(&mut rt, Key::Tab);
        frame(&mut rt);
        assert!(!rt.state.open);
        assert_eq!(focused(&rt), "after(ring)");
        shift_key(&mut rt, Key::Tab);
        space(&mut rt);
        shift_key(&mut rt, Key::Tab);
        frame(&mut rt);
        shift_key(&mut rt, Key::Tab);
        frame(&mut rt);
        assert!(!rt.state.open);
        assert_eq!(focused(&rt), "before(ring)");
    }
}

mod field_escape {
    use super::*;

    #[derive(Default)]
    struct S {
        edit: TextEdit,
        open: bool,
        hooked: bool,
        refused: usize,
        dismissals: usize,
        surface_keys: usize,
        dismiss_focuses_ok: bool,
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let root = col()
            .w_full()
            .h_full()
            .child(button("trigger").on_press(|s: &mut S| s.open = true));
        if !s.open {
            return root;
        }
        let field = text_input(&s.edit, TextStyle::new(14.0, 400.0))
            .key("field")
            .size(160.0, 25.0)
            .single_line()
            .autofocus()
            .on_edit(|s: &mut S| &mut s.edit);
        let field = if s.hooked {
            field.on_input_key(|s: &mut S, ev, _| {
                let escape = ev.key == Key::Escape;
                if escape {
                    s.refused += 1;
                }
                escape
            })
        } else {
            field
        };
        root.child(
            col()
                .key("dialog")
                .role("dialog")
                .label("Edit")
                .absolute(100.0, 40.0)
                .transition(Transition::none())
                .child(field)
                .child(button("ok"))
                .on_key(|s: &mut S, _: &KeyEvent, _: &mut Tx| {
                    s.surface_keys += 1;
                    false
                })
                .modal_tx(true, |s: &mut S, tx: &mut Tx| {
                    s.dismissals += 1;
                    if s.dismiss_focuses_ok {
                        tx.focus("ok", true);
                    }
                }),
        )
    }

    fn typing(hooked: bool) -> Runtime<S> {
        let state = S {
            hooked,
            ..S::default()
        };
        let mut rt = Runtime::new(state, view, (400.0, 300.0), Env::default());
        rt.frame(0.0);
        key(&mut rt, Key::Tab);
        space(&mut rt);
        assert_eq!(focused(&rt), "field(ring)");
        key(&mut rt, Key::Text("draft".into()));
        rt
    }

    #[test]
    fn the_input_key_hook_takes_escape_before_the_modal_and_keeps_focus_and_caret() {
        let mut rt = typing(true);
        let selection = rt.state.edit.range();
        key(&mut rt, Key::Escape);
        frame(&mut rt);
        assert_eq!((rt.state.refused, rt.state.dismissals), (1, 0));
        assert_eq!(rt.state.edit.text, "draft");
        assert_eq!(rt.state.edit.range(), selection);
        assert_eq!(focused(&rt), "field(ring)");
    }

    #[test]
    fn a_field_without_the_hook_sends_escape_to_the_modals_dismiss_past_every_on_key() {
        let mut rt = typing(false);
        key(&mut rt, Key::Escape);
        frame(&mut rt);
        assert_eq!((rt.state.surface_keys, rt.state.dismissals), (0, 1));
    }

    #[test]
    fn a_dismiss_that_keeps_the_modal_open_puts_focus_back_on_its_initial_focus() {
        let mut rt = typing(false);
        key(&mut rt, Key::Tab);
        assert_eq!(focused(&rt), "ok(ring)");
        key(&mut rt, Key::Escape);
        frame(&mut rt);
        assert_eq!(rt.state.dismissals, 1);
        assert_eq!(focused(&rt), "field(ring)");
    }

    #[test]
    fn focus_asked_for_in_a_dismiss_that_keeps_the_modal_open_wins_over_its_initial_focus() {
        let mut rt = typing(false);
        rt.update(|s: &mut S, _| s.dismiss_focuses_ok = true);
        frame(&mut rt);
        key(&mut rt, Key::Escape);
        frame(&mut rt);
        assert_eq!(rt.state.dismissals, 1);
        assert_eq!(focused(&rt), "ok(ring)");
    }
}

mod pointer_observer {
    use super::*;

    #[derive(Default)]
    struct S {
        points: Vec<(f32, f32)>,
        leaves: usize,
        presses: usize,
        rects: Vec<[f32; 4]>,
    }

    fn view(_: &S, _: &mut Cx<S>) -> El {
        el().w_full()
            .h_full()
            .child(
                col()
                    .key("dialog")
                    .absolute(40.0, 40.0)
                    .size(100.0, 100.0)
                    .modal(false, |_: &mut S| {})
                    .child(button("button").on_press(|s: &mut S| s.presses += 1)),
            )
            .child(
                el().key("tip")
                    .role("tooltip")
                    .absolute(220.0, 40.0)
                    .size(80.0, 25.0)
                    .on_drawn_layout(|s: &mut S, rect| s.rects.push(rect)),
            )
            .child(
                el().key("observer")
                    .absolute(0.0, 0.0)
                    .w_full()
                    .h_full()
                    .on_pointer_move_local(|s: &mut S, p, _| {
                        s.points.push((p.window_x, p.window_y))
                    })
                    .on_hover_change(|s: &mut S, inside, _| {
                        if !inside {
                            s.leaves += 1;
                        }
                    }),
            )
    }

    /// An element after the modal that isn't anchored inside it is inert
    /// (anomalyco/rune#1372): a window-covering observer there hears no moves and no leave, and
    /// doesn't block a press on the modal. It is still laid out and drawn.
    #[test]
    fn an_observer_after_the_modal_hears_nothing_and_takes_no_press() {
        let mut rt = Runtime::new(S::default(), view, (400.0, 300.0), Env::default());
        rt.frame(0.0);
        frame(&mut rt);
        rt.pointer_move(180.0, 50.0);
        frame(&mut rt);
        assert_eq!(rt.state.points, vec![]);
        click(&mut rt, "button");
        assert_eq!(rt.state.presses, 1);
        rt.pointer_leave();
        frame(&mut rt);
        assert_eq!(rt.state.leaves, 0);
        assert_eq!(rt.state.rects.last(), Some(&[220.0, 40.0, 80.0, 25.0]));
    }
}

mod root_pointer_observer {
    use super::*;

    #[derive(Default)]
    struct S {
        polls: Vec<f64>,
        moves: Vec<Move>,
        presses: usize,
        modal: bool,
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    struct Move {
        at: (f32, f32),
        clock: f64,
        last_poll: Option<f64>,
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let page = col()
            .child(button("plain"))
            .child(button("pressable").on_press(|s: &mut S| s.presses += 1));
        let root = el()
            .key("root")
            .w_full()
            .h_full()
            .child(page)
            .on_pointer_move_local(|s: &mut S, p, tx: &mut Tx| {
                s.moves.push(Move {
                    at: (p.window_x, p.window_y),
                    clock: tx.clock(),
                    last_poll: s.polls.last().copied(),
                });
                tx.live_only();
            });
        if !s.modal {
            return root;
        }
        root.child(
            col()
                .key("dialog")
                .absolute(200.0, 40.0)
                .size(120.0, 100.0)
                .transition(Transition::none())
                .modal(false, |_: &mut S| {})
                .child(button("in-modal").on_press(|s: &mut S| s.presses += 1)),
        )
    }

    fn runtime(modal: bool) -> Runtime<S> {
        let state = S {
            modal,
            ..S::default()
        };
        let mut rt = Runtime::new(state, view, (400.0, 300.0), Env::default());
        rt.poll = Some(|s: &mut S, now, _| {
            s.polls.push(now);
            false
        });
        rt.frame(0.0);
        frame(&mut rt);
        rt
    }

    #[test]
    fn the_root_hears_moves_over_a_pressable_child_in_the_polls_frame_and_takes_no_press() {
        let mut rt = runtime(false);
        let (x, y) = center(&rt, "pressable");
        rt.pointer_move(x, y);
        frame(&mut rt);
        let heard = *rt.state.moves.last().expect("a move over a child");
        assert_eq!(heard.at, (x, y));
        assert_eq!(Some(heard.clock), heard.last_poll);
        click(&mut rt, "pressable");
        assert_eq!(rt.state.presses, 1, "the child still takes its press");
    }

    #[test]
    fn a_press_with_no_move_before_it_still_brings_the_root_a_move() {
        let mut rt = runtime(false);
        let (x, y) = center(&rt, "pressable");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        frame(&mut rt);
        assert_eq!(rt.state.presses, 1);
        assert_eq!(rt.state.moves.last().map(|m| m.at), Some((x, y)));
    }

    #[test]
    fn the_root_hears_no_move_while_a_modal_is_open() {
        let mut rt = runtime(true);
        let (x, y) = center(&rt, "in-modal");
        for at in [(x, y), (20.0, 250.0)] {
            rt.pointer_move(at.0, at.1);
            frame(&mut rt);
        }
        click(&mut rt, "in-modal");
        assert_eq!(rt.state.presses, 1);
        assert_eq!(rt.state.moves, [], "the root is outside the modal");
    }
}

mod focus_out_by_press {
    use super::*;

    #[derive(Default)]
    struct S {
        open: bool,
        had_focus: bool,
        log: Vec<&'static str>,
        judged: Option<(f64, u64)>,
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let trigger = button("t")
            .expanded(s.open)
            .on_press(|s: &mut S, tx: &mut Tx| {
                s.log.push("t:press");
                s.open = !s.open;
                if s.open {
                    tx.focus_when_shown("pop-a", false);
                }
            });
        let root = col()
            .key("root")
            .w_full()
            .h_full()
            .child(trigger)
            .child(button("other").on_press(|s: &mut S| s.log.push("other:press")))
            .child(el().key("plain").size(80.0, 20.0));
        if !s.open {
            return root;
        }
        root.child(
            col()
                .key("pop")
                .role("dialog")
                .label("Pop")
                .transition(Transition::none())
                .anchored("t", Side::Right, Align::Start, 200.0)
                .child(button("pop-a"))
                .child(button("pop-b")),
        )
    }

    fn poll(s: &mut S, now: f64, tx: &mut Tx) -> bool {
        // The polls the library's polls judge: not one Rune runs again after a frame's
        // handlers, at the frame's clock, before their focus lands.
        let at = (now, rune::commit_generation());
        let follow_up = s.judged.is_some_and(|(clock, commits)| {
            clock == now && (commits == at.1 || tx.input_waiting())
        });
        if follow_up {
            return false;
        }
        s.judged = Some(at);
        if !s.open {
            s.had_focus = false;
            return false;
        }
        let inside = tx.focused().is_some_and(|key| key.starts_with("pop"));
        if s.had_focus && !inside {
            s.log.push("poll:close");
            s.open = false;
            s.had_focus = false;
            return true;
        }
        s.had_focus = inside;
        false
    }

    fn opened() -> Runtime<S> {
        let mut rt = Runtime::new(S::default(), view, (500.0, 300.0), Env::default());
        rt.poll = Some(poll);
        rt.frame(0.0);
        click(&mut rt, "t");
        frame(&mut rt);
        assert_eq!(focused(&rt), "pop-a");
        rt.state.log.clear();
        rt
    }

    #[test]
    fn a_press_outside_goes_through_and_poll_closes_a_frame_later() {
        let mut rt = opened();
        let (x, y) = center(&rt, "other");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        frame(&mut rt);
        assert_eq!(rt.state.log, vec!["other:press"]);
        assert!(rt.state.open, "poll ran before the frame's press");
        frame(&mut rt);
        assert_eq!(rt.state.log, vec!["other:press", "poll:close"]);
        assert_eq!(focused(&rt), "other");
    }

    #[test]
    fn a_press_on_empty_space_blurs_and_closes() {
        let mut rt = opened();
        click(&mut rt, "plain");
        frame(&mut rt);
        assert_eq!(focused(&rt), "");
        assert_eq!(rt.state.log, vec!["poll:close"]);
    }

    #[test]
    fn a_press_on_the_trigger_toggles_once_and_poll_then_sees_it_closed() {
        let mut rt = opened();
        click(&mut rt, "t");
        frame(&mut rt);
        assert_eq!(rt.state.log, vec!["t:press"]);
        assert!(!rt.state.open);
    }
}

mod two_modals {
    use super::*;

    #[derive(Default, Clone, Copy, PartialEq)]
    enum Order {
        #[default]
        After,
        Before,
        Inside,
    }

    #[derive(Default)]
    struct S {
        dialog: bool,
        select: bool,
        dialog2: bool,
        log: Vec<String>,
        order: Order,
    }

    fn btn(key: &str, label: &str) -> El {
        el().key(key)
            .role("button")
            .label(label)
            .focusable(true)
            .size(80.0, 20.0)
    }

    fn select_pop() -> El {
        col()
            .key("sel")
            .role("listbox")
            .label("Fruit")
            .focus_group()
            .focus_return("d-sel")
            .anchored("d-sel", Side::Right, Align::Start, 2.0)
            .transition(Transition::none())
            .modal(true, |s: &mut S| {
                s.log.push("sel:dismiss".into());
                s.select = false;
            })
            .children((0..3).map(|i| {
                el().key(format!("o{i}"))
                    .role("option")
                    .label(["Apple", "Banana", "Cherry"][i])
                    .focusable(true)
                    .size(80.0, 20.0)
                    .on_press(move |s: &mut S| {
                        s.log.push(format!("pick {i}"));
                        s.select = false;
                    })
            }))
            .child(btn("o-close-all", "Close all").on_press(|s: &mut S| {
                s.select = false;
                s.dialog = false;
            }))
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let page = col()
            .key("page")
            .child(btn("t", "Open dialog").on_press(|s: &mut S| s.dialog = true))
            .child(btn("p2", "Page 2"));
        let mut root = col().key("root").w_full().h_full().child(page);
        let mut dialog = None;
        if s.dialog {
            let mut d = col()
                .key("dlg")
                .role("dialog")
                .label("Settings")
                .transition(Transition::none())
                .absolute(150.0, 20.0)
                .modal(false, |s: &mut S| {
                    s.log.push("dlg:dismiss".into());
                    s.dialog = false;
                    s.select = false;
                    s.dialog2 = false;
                })
                .child(
                    btn("d-sel", "Fruit")
                        .role("combobox")
                        .on_press(|s: &mut S| s.select = true),
                )
                .child(btn("d-sub", "More…").on_press(|s: &mut S| s.dialog2 = true))
                .child(btn("d-ok", "OK"));
            if s.select && s.order == Order::Inside {
                d = d.child(select_pop());
            }
            dialog = Some(d);
        }
        let sel = (s.select && s.order != Order::Inside).then(select_pop);
        match s.order {
            Order::Before => {
                if let Some(x) = sel {
                    root = root.child(x);
                }
                if let Some(d) = dialog {
                    root = root.child(d);
                }
            }
            _ => {
                if let Some(d) = dialog {
                    root = root.child(d);
                }
                if let Some(x) = sel {
                    root = root.child(x);
                }
            }
        }
        if s.dialog2 {
            root = root.child(
                col()
                    .key("dlg2")
                    .role("alertdialog")
                    .label("Confirm")
                    .transition(Transition::none())
                    .absolute(150.0, 150.0)
                    .modal(false, |s: &mut S| {
                        s.log.push("dlg2:dismiss".into());
                        s.dialog2 = false;
                    })
                    .child(btn("d2-yes", "Yes").on_press(|s: &mut S| s.dialog2 = false))
                    .child(btn("d2-no", "No")),
            );
        }
        root
    }

    fn rt(order: Order) -> Runtime<S> {
        let mut r = Runtime::new(
            S {
                order,
                ..Default::default()
            },
            view,
            (500.0, 400.0),
            Env::default(),
        );
        r.frame(0.0);
        r
    }
    fn space(r: &mut Runtime<S>) {
        key(r, Key::Text(" ".into()));
        frame(r);
    }
    fn open_both(r: &mut Runtime<S>) {
        key(r, Key::Tab);
        assert_eq!(focused(r), "t(ring)");
        space(r);
        assert!(r.state.dialog);
        assert_eq!(
            focused(r),
            "d-sel(ring)",
            "dialog focuses its first Tab stop"
        );
        space(r);
        assert!(r.state.select);
    }

    #[test]
    fn select_after_dialog_is_the_top_modal() {
        let mut r = rt(Order::After);
        open_both(&mut r);
        assert_eq!(focused(&r), "o0(ring)", "inner modal took focus");
        key(&mut r, Key::Tab);
        assert_eq!(focused(&r), "o0(ring)");
        shift_key(&mut r, Key::Tab);
        assert_eq!(focused(&r), "o0(ring)");
        r.state.log.clear();
        let keys = ax_keys(&r);
        assert!(keys.contains(&"o0".to_owned()));
        // Since anomalyco/rune#2076 a listbox modal keeps the dialog around it and its anchor
        // readable, but not the dialog's other controls.
        assert!(
            keys.contains(&"dlg".to_owned()) && keys.contains(&"d-sel".to_owned()),
            "{keys:?}"
        );
        assert!(!keys.contains(&"d-ok".to_owned()), "{keys:?}");
        assert_eq!(
            ax_field(&r, "d-sel", "actions"),
            None,
            "the anchor takes no action"
        );
        key(&mut r, Key::Escape);
        frame(&mut r);
        assert_eq!(r.state.log, vec!["sel:dismiss"]);
        assert!(r.state.dialog && !r.state.select);
        assert_eq!(
            focused(&r),
            "d-sel(ring)",
            "focus returns inside the outer modal"
        );
        key(&mut r, Key::Tab);
        assert_eq!(focused(&r), "d-sub(ring)");
        key(&mut r, Key::Tab);
        assert_eq!(focused(&r), "d-ok(ring)");
        key(&mut r, Key::Tab);
        assert_eq!(focused(&r), "d-sel(ring)");
        key(&mut r, Key::Escape);
        frame(&mut r);
        assert!(!r.state.dialog);
        assert_eq!(
            focused(&r),
            "t(ring)",
            "outer modal returns to the page trigger"
        );
    }

    #[test]
    fn outside_press_on_outer_dialog_dismisses_inner_only_and_is_swallowed() {
        let mut r = rt(Order::After);
        open_both(&mut r);
        r.state.log.clear();
        click(&mut r, "d-ok");
        frame(&mut r);
        assert_eq!(r.state.log, vec!["sel:dismiss"]);
        assert!(r.state.dialog);
    }

    /// A modal anchored to a control inside another modal is above it, wherever it mounts in
    /// tree order. Rune `272a23c` went by tree order alone: this select became a member of the
    /// dialog, and Escape went to the dialog. Without its anchor it still does.
    #[test]
    fn select_mounted_before_dialog_but_anchored_inside_it_is_the_top_modal() {
        let mut r = rt(Order::Before);
        open_both(&mut r);
        assert_eq!(focused(&r), "o0(ring)", "inner modal took focus");
        let keys = ax_keys(&r);
        assert!(
            keys.contains(&"o0".to_owned()) && !keys.contains(&"d-ok".to_owned()),
            "{keys:?}"
        );
        r.state.log.clear();
        key(&mut r, Key::Escape);
        frame(&mut r);
        assert_eq!(r.state.log, vec!["sel:dismiss"]);
        assert_eq!(focused(&r), "d-sel(ring)");
    }

    #[test]
    fn select_inside_dialog_subtree_also_works() {
        let mut r = rt(Order::Inside);
        open_both(&mut r);
        assert_eq!(focused(&r), "o0(ring)");
        let keys = ax_keys(&r);
        assert!(keys.contains(&"dlg".to_owned()) && !keys.contains(&"d-ok".to_owned()));
        key(&mut r, Key::Escape);
        frame(&mut r);
        assert_eq!(r.state.log, vec!["sel:dismiss"]);
        assert_eq!(focused(&r), "d-sel(ring)");
    }

    #[test]
    fn both_close_in_one_commit_focus_goes_to_page_trigger() {
        let mut r = rt(Order::After);
        open_both(&mut r);
        key(&mut r, Key::Up);
        assert_eq!(focused(&r), "o-close-all(ring)");
        space(&mut r);
        frame(&mut r);
        assert!(!r.state.dialog && !r.state.select);
        assert_eq!(
            focused(&r),
            "t(ring)",
            "stack unwinds: inner's restore is gone, outer's is t"
        );
    }

    #[test]
    fn dialog_from_dialog() {
        let mut r = rt(Order::After);
        key(&mut r, Key::Tab);
        space(&mut r);
        key(&mut r, Key::Tab);
        assert_eq!(focused(&r), "d-sub(ring)");
        space(&mut r);
        assert!(r.state.dialog2);
        assert_eq!(focused(&r), "d2-yes(ring)");
        assert_eq!(ax_role(&r, "dlg2").as_deref(), Some("alert-dialog"));
        assert!(ax_role(&r, "dlg").is_none(), "outer dialog not in tree");
        key(&mut r, Key::Escape);
        frame(&mut r);
        assert_eq!(r.state.log, vec!["dlg2:dismiss"]);
        assert_eq!(focused(&r), "d-sub(ring)");
        assert_eq!(ax_role(&r, "dlg").as_deref(), Some("dialog"));
    }
}

mod anchored_in_modal {
    use super::*;

    #[derive(Default, Clone, Copy, PartialEq)]
    enum Ov {
        #[default]
        AfterAnchoredInside,
        AfterAnchoredOutside,
        BeforeAnchoredInside,
    }

    #[derive(Default)]
    struct S {
        pop: bool,
        log: Vec<String>,
        ov: Ov,
    }

    fn btn(key: &str) -> El {
        el().key(key)
            .role("button")
            .label(key)
            .focusable(true)
            .size(60.0, 20.0)
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let page = col().key("page").child(btn("t")).child(btn("page-b"));
        let dlg = col()
            .key("dlg")
            .role("dialog")
            .label("D")
            .transition(Transition::none())
            .absolute(150.0, 20.0)
            .modal(true, |s: &mut S| {
                s.log.push("dlg:dismiss".into());
            })
            .child(btn("d-a").on_press(|s: &mut S| s.pop = !s.pop))
            .child(btn("d-b"));
        let anchor = if s.ov == Ov::AfterAnchoredOutside {
            "page-b"
        } else {
            "d-a"
        };
        let pop = col()
            .key("pop")
            .role("dialog")
            .label("Popover")
            .transition(Transition::none())
            .anchored(anchor, Side::Right, Align::Start, 100.0)
            .child(btn("pop-a").on_press(|s: &mut S| s.log.push("pop-a:press".into())));
        let mut root = col().key("root").w_full().h_full().child(page);
        match (s.pop, s.ov) {
            (true, Ov::BeforeAnchoredInside) => root = root.child(pop).child(dlg),
            (true, _) => root = root.child(dlg).child(pop),
            (false, _) => root = root.child(dlg),
        }
        root
    }

    fn rt(ov: Ov) -> Runtime<S> {
        let mut r = Runtime::new(
            S {
                ov,
                ..Default::default()
            },
            view,
            (500.0, 300.0),
            Env::default(),
        );
        r.frame(0.0);
        frame(&mut r);
        r
    }

    #[test]
    fn overlay_after_modal_anchored_inside_is_a_member() {
        let mut r = rt(Ov::AfterAnchoredInside);
        assert_eq!(
            focused(&r),
            "d-a",
            "modal focused its first Tab stop on open"
        );
        key(&mut r, Key::Text(" ".into()));
        frame(&mut r);
        assert!(r.state.pop);
        key(&mut r, Key::Tab);
        assert_eq!(focused(&r), "d-b(ring)");
        key(&mut r, Key::Tab);
        assert_eq!(focused(&r), "pop-a(ring)");
        key(&mut r, Key::Tab);
        assert_eq!(focused(&r), "d-a(ring)");
        r.state.log.clear();
        click(&mut r, "pop-a");
        assert_eq!(r.state.log, vec!["pop-a:press"]);
        let keys = ax_keys(&r);
        assert!(keys.contains(&"pop-a".to_owned()), "{keys:?}");
        r.state.log.clear();
        key(&mut r, Key::Escape);
        assert_eq!(r.state.log, vec!["dlg:dismiss"]);
    }

    /// Only the modal's subtree and overlays anchored inside it join its trap
    /// (anomalyco/rune#1372). A later overlay anchored to the page is inert with the page.
    #[test]
    fn overlay_after_modal_anchored_outside_is_inert() {
        let mut r = rt(Ov::AfterAnchoredOutside);
        key(&mut r, Key::Text(" ".into()));
        frame(&mut r);
        assert!(r.state.pop);
        key(&mut r, Key::Tab);
        key(&mut r, Key::Tab);
        assert_eq!(focused(&r), "d-a(ring)", "Tab wraps inside the dialog");
        let keys = ax_keys(&r);
        assert!(!keys.contains(&"pop-a".to_owned()), "{keys:?}");
    }

    #[test]
    fn overlay_before_modal_anchored_inside_is_a_member_and_placed() {
        let placed = |ov| {
            let mut r = rt(ov);
            key(&mut r, Key::Text(" ".into()));
            frame(&mut r);
            assert!(r.state.pop);
            let keys = ax_keys(&r);
            assert!(
                keys.contains(&"pop-a".to_owned()),
                "member by anchor: {keys:?}"
            );
            rect(&r, "pop")
        };
        assert_eq!(
            placed(Ov::BeforeAnchoredInside),
            placed(Ov::AfterAnchoredInside),
            "an overlay is placed beside its anchor wherever it comes in tree order"
        );
    }
}

mod focus_out_by_keys {
    use super::*;

    #[derive(Default)]
    struct S {
        open: bool,
        log: Vec<String>,
        had_focus: bool,
    }

    fn view(s: &S, _cx: &mut Cx<S>) -> El {
        let trig = el()
            .key("t")
            .role("button")
            .label("Open")
            .focusable(true)
            .size(80.0, 20.0)
            .on_press(|s: &mut S, tx: &mut Tx| {
                s.open = !s.open;
                if s.open {
                    tx.focus_when_shown("pop-a", true);
                }
            });
        let after = el()
            .key("after")
            .role("button")
            .label("After")
            .focusable(true)
            .size(80.0, 20.0);
        let mut root = col().key("root").w_full().h_full().child(trig).child(after);
        if s.open {
            root = root.child(
                col()
                    .key("pop")
                    .role("dialog")
                    .label("Pop")
                    .transition(Transition::none())
                    .anchored("t", Side::Right, Align::Start, 100.0)
                    .child(
                        el().key("pop-a")
                            .role("button")
                            .label("A")
                            .focusable(true)
                            .size(60.0, 20.0),
                    )
                    .child(
                        el().key("pop-b")
                            .role("button")
                            .label("B")
                            .focusable(true)
                            .size(60.0, 20.0),
                    ),
            );
        }
        root
    }

    fn poll(s: &mut S, _c: f64, tx: &mut Tx) -> bool {
        let k = tx.focused().map(str::to_owned);
        s.log.push(format!("poll focused={k:?}"));
        if !s.open {
            s.had_focus = false;
            return false;
        }
        let inside = k.as_deref().is_some_and(|k| k.starts_with("pop"));
        if s.had_focus && !inside {
            s.open = false;
            s.had_focus = false;
            s.log.push("close:focus-out".into());
            return true;
        }
        s.had_focus = inside;
        false
    }

    fn rt() -> Runtime<S> {
        let mut r = Runtime::new(S::default(), view, (500.0, 300.0), Env::default());
        r.poll = Some(poll);
        r.frame(0.0);
        r
    }

    #[test]
    fn poll_reads_focus_every_frame() {
        let mut r = rt();
        key(&mut r, Key::Tab);
        frame(&mut r);
        assert!(
            r.state.log.iter().any(|l| l == "poll focused=Some(\"t\")"),
            "{:?}",
            r.state.log
        );
    }

    #[test]
    fn tab_out_of_last_item_closes_via_poll() {
        let mut r = rt();
        key(&mut r, Key::Tab);
        key(&mut r, Key::Enter);
        if !r.state.open {
            key(&mut r, Key::Text(" ".into()));
        }
        frame(&mut r);
        assert!(r.state.open);
        assert_eq!(focused(&r), "pop-a(ring)");
        key(&mut r, Key::Tab);
        assert_eq!(focused(&r), "pop-b(ring)");
        key(&mut r, Key::Tab);
        frame(&mut r);
        assert!(!r.state.open, "{:?}", r.state.log);
        assert_eq!(focused(&r), "t(ring)");
    }

    #[test]
    fn shift_tab_from_first_item_goes_to_after_not_trigger() {
        let mut r = rt();
        key(&mut r, Key::Tab);
        key(&mut r, Key::Text(" ".into()));
        frame(&mut r);
        assert_eq!(focused(&r), "pop-a(ring)");
        shift_key(&mut r, Key::Tab);
        frame(&mut r);
        assert_eq!(focused(&r), "after(ring)");
        assert!(!r.state.open);
    }

    #[test]
    fn closing_a_nonmodal_popup_that_holds_focus_drops_focus() {
        let mut r = rt();
        key(&mut r, Key::Tab);
        key(&mut r, Key::Text(" ".into()));
        frame(&mut r);
        assert_eq!(focused(&r), "pop-a(ring)");
        r.state.open = false;
        r.state.had_focus = false;
        r.update(|s: &mut S, _| {
            s.open = false;
        });
        frame(&mut r);
        frame(&mut r);
        assert_eq!(
            focused(&r),
            "after(ring)",
            "focus falls to the neighbour, not the trigger, without focus_return"
        );
    }
}

mod keys_nonmodal {
    use super::*;

    #[derive(Default)]
    struct S {
        open: bool,
        log: Vec<String>,
        modal: bool,
        root_takes_escape: bool,
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let trig = el()
            .key("t")
            .role("button")
            .label("Open")
            .focusable(true)
            .size(80.0, 20.0)
            .on_press(|s: &mut S, tx: &mut Tx| {
                s.open = !s.open;
                if s.open {
                    tx.focus_when_shown("pop-a", true);
                }
            })
            .on_key(|s: &mut S, ev: &KeyEvent, _| {
                s.log.push(format!("t:{:?}", ev.key));
                false
            });
        let other = el()
            .key("other")
            .role("button")
            .label("Other")
            .focusable(true)
            .size(80.0, 20.0);
        let mut root = col()
            .key("root")
            .w_full()
            .h_full()
            .child(trig)
            .child(other)
            .on_key(|s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                s.log
                    .push(format!("root:{:?} focused={:?}", ev.key, tx.focused()));
                if ev.key == Key::Escape && s.root_takes_escape && s.open {
                    s.open = false;
                    s.log.push("root closes".into());
                    return true;
                }
                false
            });
        if s.open {
            let mut pop = col()
                .key("pop")
                .role("dialog")
                .label("Pop")
                .transition(Transition::none())
                .anchored("t", Side::Right, Align::Start, 100.0)
                .on_key(|s: &mut S, ev: &KeyEvent, _| {
                    s.log.push(format!("pop:{:?}", ev.key));
                    if ev.key == Key::Escape {
                        s.open = false;
                        return true;
                    }
                    false
                })
                .child(
                    el().key("pop-a")
                        .role("button")
                        .label("A")
                        .focusable(true)
                        .size(60.0, 20.0),
                );
            if s.modal {
                pop = pop.modal(false, |s: &mut S| {
                    s.log.push("modal dismiss".into());
                    s.open = false;
                });
            }
            root = root.child(pop);
        }
        root
    }

    fn app_key(s: &mut S, ev: &KeyEvent, tx: &mut Tx) -> bool {
        s.log
            .push(format!("app:{:?} focused={:?}", ev.key, tx.focused()));
        false
    }

    fn rt(s: S) -> Runtime<S> {
        let mut r = Runtime::new(s, view, (500.0, 300.0), Env::default());
        r.on_key = Some(app_key);
        r.frame(0.0);
        r
    }

    #[test]
    fn popup_on_key_sees_escape_only_with_focus_inside() {
        let mut r = rt(S::default());
        key(&mut r, Key::Tab);
        key(&mut r, Key::Text(" ".into()));
        frame(&mut r);
        assert!(r.state.open);
        assert_eq!(focused(&r), "pop-a(ring)");
        shift_key(&mut r, Key::Tab);
        assert_eq!(focused(&r), "other(ring)");
        r.state.log.clear();
        key(&mut r, Key::Escape);
        assert!(
            r.state.open,
            "Escape with focus outside doesn't reach the popup"
        );
        assert_eq!(
            r.state.log,
            vec![
                "root:Escape focused=Some(\"other\")",
                "app:Escape focused=Some(\"other\")"
            ]
        );
        click(&mut r, "pop-a");
        r.state.log.clear();
        key(&mut r, Key::Escape);
        assert_eq!(r.state.log, vec!["pop:Escape"]);
        assert!(!r.state.open);
    }

    #[test]
    fn root_on_key_is_a_window_level_escape_while_anything_is_focused() {
        let mut r = rt(S {
            root_takes_escape: true,
            ..Default::default()
        });
        key(&mut r, Key::Tab);
        key(&mut r, Key::Text(" ".into()));
        frame(&mut r);
        shift_key(&mut r, Key::Tab);
        r.state.log.clear();
        key(&mut r, Key::Escape);
        assert!(!r.state.open, "root on_key closed it: {:?}", r.state.log);
    }

    #[test]
    fn nothing_focused_root_on_key_is_skipped_app_on_key_runs() {
        let mut r = rt(S {
            open: true,
            ..Default::default()
        });
        frame(&mut r);
        assert_eq!(focused(&r), "");
        r.state.log.clear();
        key(&mut r, Key::Escape);
        assert_eq!(r.state.log, vec!["app:Escape focused=None"]);
        assert!(r.state.open);
    }

    #[test]
    fn under_a_modal_root_on_key_is_cut_off() {
        let mut r = rt(S {
            modal: true,
            ..Default::default()
        });
        key(&mut r, Key::Tab);
        key(&mut r, Key::Text(" ".into()));
        frame(&mut r);
        assert!(r.state.open);
        r.state.log.clear();
        key(&mut r, Key::Text("x".into()));
        assert_eq!(
            r.state.log,
            vec!["pop:Text(\"x\")", "app:Text(\"x\") focused=Some(\"pop-a\")"]
        );
    }
}

mod window_focus_reaches_the_root_only {
    use super::*;

    #[derive(Default)]
    struct S {
        log: Vec<String>,
        open: bool,
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let mut root = col()
            .key("root")
            .w_full()
            .h_full()
            .on_window_focus(|s: &mut S, focused: bool, _tx: &mut Tx| {
                s.log.push(format!("root:window_focus {focused}"));
                if !focused {
                    s.open = false;
                }
            })
            .child(
                el().key("b")
                    .role("button")
                    .label("B")
                    .focusable(true)
                    .size(60.0, 20.0),
            );
        if s.open {
            root = root.child(el().key("pop").size(50.0, 50.0).on_window_focus(
                |s: &mut S, focused: bool, _| s.log.push(format!("pop:window_focus {focused}")),
            ));
        }
        root
    }

    #[test]
    fn window_focus_reaches_root_handler() {
        let mut r = Runtime::new(
            S {
                open: true,
                ..Default::default()
            },
            view,
            (300.0, 200.0),
            Env::default(),
        );
        r.frame(0.0);
        r.window_focus(true);
        frame(&mut r);
        r.window_focus(false);
        frame(&mut r);
        assert!(
            r.state.log.contains(&"root:window_focus false".to_owned()),
            "{:?}",
            r.state.log
        );
        assert!(
            !r.state.open,
            "a root handler can close popups on window blur"
        );
        r.state.log.clear();
        r.window_focus(false);
        frame(&mut r);
        assert!(r.state.log.is_empty(), "{:?}", r.state.log);
    }

    #[test]
    fn window_focus_on_a_non_root_element() {
        let mut r = Runtime::new(
            S {
                open: true,
                ..Default::default()
            },
            view,
            (300.0, 200.0),
            Env::default(),
        );
        r.frame(0.0);
        r.window_focus(true);
        frame(&mut r);
        r.state.open = true;
        r.window_focus(false);
        frame(&mut r);
        let pop_heard = r.state.log.iter().any(|l| l.starts_with("pop:"));
        assert!(!pop_heard, "a non-root on_window_focus is not called");
    }
}

mod focus_asked_as_a_modal_opens {
    use super::*;

    #[derive(Clone, Copy, Default, PartialEq)]
    enum Ask {
        #[default]
        Nothing,
        Focus,
        FocusWhenShown,
    }

    #[derive(Default)]
    struct S {
        open: bool,
        ask: Ask,
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let trigger = button("trigger").on_press(|s: &mut S, tx: &mut Tx| {
            s.open = true;
            match s.ask {
                Ask::Nothing => {}
                Ask::Focus => tx.focus("cancel", tx.by_keys()),
                Ask::FocusWhenShown => tx.focus_when_shown("cancel", tx.by_keys()),
            }
        });
        let root = col().w_full().h_full().child(trigger);
        if !s.open {
            return root;
        }
        root.child(
            col()
                .key("alert")
                .role("alertdialog")
                .label("Delete?")
                .absolute(100.0, 40.0)
                .transition(Transition::none())
                .child(button("delete").autofocus())
                .child(button("cancel").autofocus())
                .modal(false, |_: &mut S| {}),
        )
    }

    fn opened_from_the_keyboard(ask: Ask) -> Runtime<S> {
        let state = S { open: false, ask };
        let mut rt = Runtime::new(state, view, (400.0, 300.0), Env::default());
        rt.frame(0.0);
        key(&mut rt, Key::Tab);
        space(&mut rt);
        frame(&mut rt);
        rt
    }

    #[test]
    fn the_first_autofocus_in_tree_order_takes_a_modals_initial_focus() {
        let rt = opened_from_the_keyboard(Ask::Nothing);
        assert_eq!(focused(&rt), "delete(ring)");
    }

    #[test]
    fn focus_asked_for_in_the_opening_handler_wins_over_an_earlier_autofocus() {
        for ask in [Ask::Focus, Ask::FocusWhenShown] {
            let rt = opened_from_the_keyboard(ask);
            assert_eq!(focused(&rt), "cancel(ring)");
        }
    }

    #[test]
    fn focus_asked_for_by_a_press_arrives_without_the_ring() {
        let state = S {
            open: false,
            ask: Ask::FocusWhenShown,
        };
        let mut rt = Runtime::new(state, view, (400.0, 300.0), Env::default());
        rt.frame(0.0);
        click(&mut rt, "trigger");
        frame(&mut rt);
        assert_eq!(focused(&rt), "cancel");
    }
}

mod dialog_semantics {
    use super::*;

    #[derive(Default, Clone, Copy, PartialEq)]
    enum Kind {
        #[default]
        Dialog,
        Alert,
        Plain,
        Empty,
    }

    #[derive(Default)]
    struct S {
        open: bool,
        kind: Kind,
        tip: bool,
        log: Vec<String>,
    }

    fn btn(key: &str, label: &str) -> El {
        el().key(key)
            .role("button")
            .label(label)
            .focusable(true)
            .size(80.0, 20.0)
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let mut trig = btn("t", "Delete").on_press(|s: &mut S| s.open = true);
        if s.tip {
            trig = trig.described_by("tip");
        }
        let mut root = col()
            .key("root")
            .w_full()
            .h_full()
            .child(trig)
            .child(btn("p2", "Next"));
        if s.tip {
            root = root.child(
                col()
                    .key("tip")
                    .role("tooltip")
                    .transition(Transition::none())
                    .anchored("t", Side::Top, Align::Center, 4.0)
                    .child(text("Removes the file forever")),
            );
        }
        if s.open {
            let base = col()
                .key("dlg")
                .transition(Transition::none())
                .absolute(150.0, 20.0)
                .modal(false, |s: &mut S| {
                    s.log.push("dismiss".into());
                    s.open = false;
                });
            let dlg = match s.kind {
                Kind::Dialog => base
                    .role("dialog")
                    .labelled_by("dlg-title")
                    .described_by("dlg-body"),
                Kind::Alert => base
                    .role("alertdialog")
                    .labelled_by("dlg-title")
                    .described_by("dlg-body"),
                Kind::Plain => base.label("Plain"),
                Kind::Empty => base.role("dialog").label("Busy"),
            };
            let dlg = if s.kind == Kind::Empty {
                dlg.child(
                    el().key("dlg-title")
                        .role("heading")
                        .child(text("Working…")),
                )
            } else {
                dlg.child(
                    el().key("dlg-title")
                        .role("heading")
                        .child(text("Delete file?")),
                )
                .child(
                    el().key("dlg-body")
                        .role("paragraph")
                        .child(text("This can't be undone.")),
                )
                .child(btn("ok", "Delete"))
                .child(btn("cancel", "Cancel").autofocus())
            };
            root = root.child(dlg);
        }
        root
    }

    fn rt(kind: Kind) -> Runtime<S> {
        let mut r = Runtime::new(
            S {
                kind,
                ..Default::default()
            },
            view,
            (500.0, 300.0),
            Env::default(),
        );
        r.frame(0.0);
        r
    }
    fn open(r: &mut Runtime<S>) {
        key(r, Key::Tab);
        key(r, Key::Text(" ".into()));
        frame(r);
        assert!(r.state.open);
    }

    #[test]
    fn dialog_role_name_description_modal_state_and_autofocus() {
        let mut r = rt(Kind::Dialog);
        open(&mut r);
        assert_eq!(ax_role(&r, "dlg").as_deref(), Some("dialog"));
        assert_eq!(ax_text(&r, "dlg", "name").as_deref(), Some("Delete file?"));
        assert_eq!(
            ax_text(&r, "dlg", "description").as_deref(),
            Some("This can't be undone.")
        );
        let states = ax_field(&r, "dlg", "states");
        assert!(
            states
                .unwrap()
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v == "modal")
        );
        assert_eq!(
            focused(&r),
            "cancel(ring)",
            "El::autofocus wins over the first Tab stop"
        );
    }

    #[test]
    fn alertdialog_role() {
        let mut r = rt(Kind::Alert);
        open(&mut r);
        assert_eq!(ax_role(&r, "dlg").as_deref(), Some("alert-dialog"));
        assert!(
            ax_field(&r, "dlg", "states")
                .unwrap()
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v == "modal")
        );
    }

    #[test]
    fn plain_modal_box_is_a_dialog() {
        let mut r = rt(Kind::Plain);
        open(&mut r);
        assert_eq!(
            ax_role(&r, "dlg").as_deref(),
            Some("dialog"),
            "group() returns Dialog for a modal box (roles.rs:117)"
        );
    }

    #[test]
    fn modal_without_focusable_content() {
        let mut r = rt(Kind::Empty);
        open(&mut r);
        let fo = focused(&r);
        assert!(fo.starts_with("dlg"), "{fo}");
        key(&mut r, Key::Tab);
        assert!(focused(&r).starts_with("dlg"));
        key(&mut r, Key::Escape);
        frame(&mut r);
        assert_eq!(r.state.log, vec!["dismiss"]);
        assert_eq!(focused(&r), "t(ring)");
    }

    #[test]
    fn tooltip_role_and_described_by() {
        let mut r = rt(Kind::Dialog);
        r.state.tip = true;
        r.update(|_: &mut S, _| {});
        frame(&mut r);
        assert_eq!(ax_role(&r, "tip").as_deref(), Some("tooltip"));
        assert_eq!(
            ax_text(&r, "tip", "name").as_deref(),
            Some("Removes the file forever"),
            "tooltip named from content"
        );
        assert_eq!(
            ax_text(&r, "t", "description").as_deref(),
            Some("Removes the file forever")
        );
        r.update(|s: &mut S, _| s.tip = false);
        frame(&mut r);
        assert_eq!(ax_text(&r, "t", "description"), None);
    }
}

mod unbuilt_virtual_rows {
    use std::cell::RefCell;

    use rune::{GrowthSpec, ScrollSpec};

    use super::*;

    #[derive(Default)]
    struct Rows {
        built: RefCell<Vec<usize>>,
    }

    fn view(_: &Rows, _: &mut Cx<Rows>) -> El {
        let rows = col()
            .key("rows")
            .growth(GrowthSpec::default())
            .virtual_rows(
                200,
                20.0,
                |_: &Rows, i| format!("r{i}").into(),
                |s: &Rows, i| {
                    s.built.borrow_mut().push(i);
                    button("row")
                },
            );
        col()
            .key("viewport")
            .size(200.0, 100.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(rows)
    }

    fn scroll_to(rt: &mut Runtime<Rows>, row: &'static str) {
        rt.update(move |_, tx: &mut Tx| tx.scroll_into_view(row));
        for _ in 0..30 {
            frame(rt);
        }
    }

    fn scrolled_to_the_end(focus_first: bool) -> (Vec<usize>, Runtime<Rows>) {
        let mut rt = Runtime::new(Rows::default(), view, (400.0, 300.0), Env::default());
        frame(&mut rt);
        if focus_first {
            rt.update(|_, tx: &mut Tx| tx.focus("r0", true));
            frame(&mut rt);
            assert_eq!(focused(&rt), "r0(ring)");
        }
        scroll_to(&mut rt, "r199");
        rt.state.built.borrow_mut().clear();
        rt.invalidate();
        frame(&mut rt);
        (rt.state.built.take(), rt)
    }

    #[test]
    fn the_view_code_in_a_row_scrolled_far_out_does_not_run() {
        let (built, _) = scrolled_to_the_end(false);
        assert!(built.contains(&199), "{built:?}");
        assert!(!built.contains(&0), "{built:?}");
    }

    #[test]
    fn a_focused_button_scrolled_far_out_keeps_focus_and_stays_built() {
        let (built, mut rt) = scrolled_to_the_end(true);
        assert!(built.contains(&199), "{built:?}");
        assert!(built.contains(&0), "{built:?}");
        assert!(!built.contains(&1), "only the focused row: {built:?}");
        assert_eq!(focused(&rt), "", "no element drawn has it");
        scroll_to(&mut rt, "r0");
        assert_eq!(focused(&rt), "r0(ring)");
    }
}
