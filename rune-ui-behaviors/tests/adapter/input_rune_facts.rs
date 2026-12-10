//! Rune `beb1ab7` input, pointer-repeat, and modal-scope facts that Waves 1 through 5 depend on:
//! - `El::on_key_preview` and `El::on_input_paste` on focused `text_input` fields
//! - `El::on_key_up`, `Runtime::key_up`, and `KeyReleases` focus-move routing
//! - `Tx::drag_repeat_after` held-press repeats on `El::on_drag`
//! - `El::on_any_press` passive outside-press observation and modal gating
//! - `Runtime::on_key`, `Tx::announce`, and `ModalScope` sibling vs anchored overlays under modals

use crate::common;

use std::time::Duration;

use common::combobox::announced;
use common::drive::{FRAME, click, focus, focused, has, plain};
use rune::{
    ClipboardContent, Cx, Drag, El, Env, Key, KeyEvent, LiveRegion, Mods, Phase, PhysicalInput,
    PhysicalKeyCode, PointerButton, PointerEvent, Runtime, TextEdit, TextStyle, Tx, col, el,
    text_input,
};

const CMD: Mods = Mods {
    shift: false,
    ctrl: false,
    alt: false,
    cmd: true,
    logo: false,
};

mod key_preview {
    use super::*;

    #[derive(Default)]
    struct S {
        edit: TextEdit,
        log: Vec<String>,
        consume_escape: bool,
        consume_command_v: bool,
        intercept_paste: bool,
        modal_open: bool,
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let field = text_input(&s.edit, TextStyle::new(14.0, 400.0))
            .single_line()
            .key("field")
            .label("Amount")
            .size(160.0, 24.0)
            .on_edit(|s: &mut S| &mut s.edit)
            .on_input_key(|s: &mut S, ev: &KeyEvent, _: &mut Tx| {
                s.log.push(format!("input_key:{:?}", ev.key));
                false
            })
            .on_input_paste(|s: &mut S, content: &ClipboardContent, _: &mut Tx| {
                s.log.push(format!("input_paste:{}", content.text()));
                if s.intercept_paste {
                    let digits: String = content
                        .text()
                        .chars()
                        .filter(|c| c.is_ascii_digit())
                        .collect();
                    s.edit.insert(&digits);
                    true
                } else {
                    false
                }
            });

        let mut root = col()
            .key("root")
            .size(300.0, 200.0)
            .on_key_preview(|s: &mut S, ev: &KeyEvent, _: &mut Tx| {
                s.log.push(format!("root_preview:{:?}", ev.key));
                match ev.key {
                    Key::Escape => s.consume_escape,
                    Key::Command('v') => s.consume_command_v,
                    _ => false,
                }
            })
            .child(
                col()
                    .key("wrapper")
                    .on_key_preview(|s: &mut S, ev: &KeyEvent, _: &mut Tx| {
                        s.log.push(format!("wrapper_preview:{:?}", ev.key));
                        false
                    })
                    .child(field),
            );

        if s.modal_open {
            root = root.child(
                col()
                    .key("dialog")
                    .role("dialog")
                    .label("Modal")
                    .size(200.0, 120.0)
                    .modal(false, |s: &mut S| s.modal_open = false)
                    .on_key_preview(|s: &mut S, ev: &KeyEvent, _: &mut Tx| {
                        s.log.push(format!("modal_preview:{:?}", ev.key));
                        false
                    })
                    .child(
                        el().key("modal-btn")
                            .role("button")
                            .label("OK")
                            .focusable(true)
                            .size(80.0, 24.0),
                    ),
            );
        }

        root
    }

    #[test]
    fn on_key_preview_intercepts_escape_on_focused_text_input_without_blurring() {
        let mut rt = Runtime::new(
            S {
                consume_escape: true,
                ..S::default()
            },
            view,
            (300.0, 200.0),
            Env::default(),
        );
        rt.frame(0.0);
        focus(&mut rt, "field");
        assert_eq!(focused(&rt), "field(ring)");

        plain(&mut rt, Key::Escape);
        assert_eq!(
            rt.state.log,
            ["root_preview:Escape"],
            "outer preview runs first and consuming stops inner preview and input_key"
        );
        assert_eq!(
            focused(&rt),
            "field(ring)",
            "consuming Escape in on_key_preview prevents the text field from blurring"
        );
    }

    #[test]
    fn on_key_preview_passing_escape_lets_field_handle_and_blur() {
        let mut rt = Runtime::new(S::default(), view, (300.0, 200.0), Env::default());
        rt.frame(0.0);
        focus(&mut rt, "field");
        assert_eq!(focused(&rt), "field(ring)");

        plain(&mut rt, Key::Escape);
        assert_eq!(
            rt.state.log,
            [
                "root_preview:Escape",
                "wrapper_preview:Escape",
                "input_key:Escape"
            ],
            "passing previews run outermost-first before on_input_key"
        );
        assert_eq!(
            focused(&rt),
            "",
            "unconsumed Escape reaches the text editor and blurs the field"
        );
    }

    #[test]
    fn on_key_preview_sees_command_v_while_runtime_paste_routes_to_on_input_paste() {
        let mut rt = Runtime::new(
            S {
                consume_command_v: true,
                intercept_paste: true,
                ..S::default()
            },
            view,
            (300.0, 200.0),
            Env::default(),
        );
        rt.frame(0.0);
        focus(&mut rt, "field");

        rt.key(KeyEvent {
            key: Key::Command('v'),
            mods: CMD,
        });
        rt.frame(FRAME);
        assert_eq!(
            rt.state.log,
            ["root_preview:Command('v')"],
            "Cmd/Ctrl+V reaches on_key_preview before Rune queues a paste request"
        );

        rt.state.log.clear();
        rt.paste("a1b2c3");
        rt.frame(FRAME);
        assert_eq!(
            rt.state.log,
            ["input_paste:a1b2c3"],
            "Runtime::paste bypasses key handlers and delivers directly to El::on_input_paste"
        );
        assert_eq!(
            rt.state.edit.text, "123",
            "on_input_paste returning true replaces default plain-text insertion"
        );

        rt.state.log.clear();
        rt.state.intercept_paste = false;
        rt.paste("99");
        rt.frame(FRAME);
        assert_eq!(rt.state.log, ["input_paste:99"]);
        assert_eq!(
            rt.state.edit.text, "12399",
            "on_input_paste returning false falls back to default editor insertion"
        );
    }

    #[test]
    fn on_key_preview_stops_at_modal_boundary() {
        let mut rt = Runtime::new(
            S {
                modal_open: true,
                ..S::default()
            },
            view,
            (300.0, 200.0),
            Env::default(),
        );
        rt.frame(0.0);
        focus(&mut rt, "modal-btn");

        plain(&mut rt, Key::Down);
        assert_eq!(
            rt.state.log,
            ["modal_preview:Down"],
            "previews behind the open modal do not run; previews inside the modal do"
        );
    }
}

mod key_up {
    use super::*;

    #[derive(Default)]
    struct S {
        log: Vec<String>,
        move_focus_on_down: bool,
        modal_open: bool,
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let mut root = col()
            .key("root")
            .size(300.0, 200.0)
            .on_key_up(|s: &mut S, ev: &KeyEvent, _: &mut Tx| {
                s.log.push(format!("root_up:{:?}", ev.key));
                true
            })
            .child(
                el().key("a")
                    .role("slider")
                    .label("A")
                    .focusable(true)
                    .size(80.0, 24.0)
                    .on_key(|s: &mut S, ev: &KeyEvent, tx: &mut Tx| {
                        s.log.push(format!("a_down:{:?}", ev.key));
                        if s.move_focus_on_down {
                            tx.focus("b", true);
                        }
                        true
                    })
                    .on_key_up(|s: &mut S, ev: &KeyEvent, _: &mut Tx| {
                        s.log.push(format!("a_up:{:?}", ev.key));
                        true
                    }),
            )
            .child(
                el().key("b")
                    .role("slider")
                    .label("B")
                    .focusable(true)
                    .size(80.0, 24.0)
                    .on_key_up(|s: &mut S, ev: &KeyEvent, _: &mut Tx| {
                        s.log.push(format!("b_up:{:?}", ev.key));
                        true
                    }),
            );

        if s.modal_open {
            root = root.child(
                col()
                    .key("dialog")
                    .role("dialog")
                    .label("Modal")
                    .size(200.0, 120.0)
                    .modal(false, |s: &mut S| s.modal_open = false)
                    .child(
                        el().key("modal-btn")
                            .role("button")
                            .label("OK")
                            .focusable(true)
                            .size(80.0, 24.0),
                    ),
            );
        }

        root
    }

    #[test]
    fn on_key_up_receives_releases_from_runtime_key_up_and_physical_key_input() {
        let mut rt = Runtime::new(S::default(), view, (300.0, 200.0), Env::default());
        rt.frame(0.0);
        focus(&mut rt, "a");

        plain(&mut rt, Key::Right);
        assert!(rt.key_up(KeyEvent::from(Key::Right)));
        rt.frame(FRAME);
        assert_eq!(rt.state.log, ["a_down:Right", "a_up:Right"]);

        rt.state.log.clear();
        let mods = Mods::default();
        rt.physical_key_input(
            PhysicalInput::Key {
                key: PhysicalKeyCode::ArrowLeft,
                mods,
                pressed: true,
                repeat: false,
                text: None,
                consumed_mods: Mods::default(),
            },
            KeyEvent::from(Key::Left),
            None,
        );
        rt.frame(FRAME);
        rt.physical_key_input(
            PhysicalInput::Key {
                key: PhysicalKeyCode::ArrowLeft,
                mods,
                pressed: false,
                repeat: false,
                text: None,
                consumed_mods: Mods::default(),
            },
            KeyEvent::from(Key::Left),
            None,
        );
        rt.frame(FRAME);
        assert_eq!(rt.state.log, ["a_down:Left", "a_up:Left"]);
    }

    #[test]
    fn on_key_up_routes_to_pressed_element_even_after_focus_moves() {
        let mut rt = Runtime::new(
            S {
                move_focus_on_down: true,
                ..S::default()
            },
            view,
            (300.0, 200.0),
            Env::default(),
        );
        rt.frame(0.0);
        focus(&mut rt, "a");

        let mods = Mods::default();
        rt.physical_key_input(
            PhysicalInput::Key {
                key: PhysicalKeyCode::ArrowRight,
                mods,
                pressed: true,
                repeat: false,
                text: None,
                consumed_mods: Mods::default(),
            },
            KeyEvent::from(Key::Right),
            None,
        );
        rt.frame(FRAME);
        assert_eq!(focused(&rt), "b(ring)", "key-down moved focus from a to b");

        rt.physical_key_input(
            PhysicalInput::Key {
                key: PhysicalKeyCode::ArrowRight,
                mods,
                pressed: false,
                repeat: false,
                text: None,
                consumed_mods: Mods::default(),
            },
            KeyEvent::from(Key::Right),
            None,
        );
        rt.frame(FRAME);
        assert_eq!(
            rt.state.log,
            ["a_down:Right", "a_up:Right"],
            "KeyReleases routes the release to a first even though b now has focus"
        );
    }

    #[test]
    fn on_key_up_does_not_bubble_past_active_modal() {
        let mut rt = Runtime::new(
            S {
                modal_open: true,
                ..S::default()
            },
            view,
            (300.0, 200.0),
            Env::default(),
        );
        rt.frame(0.0);
        focus(&mut rt, "modal-btn");

        rt.key_up(KeyEvent::from(Key::Right));
        rt.frame(FRAME);
        assert!(
            rt.state.log.is_empty(),
            "root's on_key_up outside the modal is blocked while the modal is open"
        );
    }
}

mod drag_repeat {
    use super::*;

    #[derive(Default)]
    struct S {
        steps: usize,
        repeats: usize,
        ups: Vec<bool>,
    }

    fn view(_: &S, _: &mut Cx<S>) -> El {
        col().size(200.0, 100.0).child(
            el().key("inc")
                .role("button")
                .label("Increment")
                .size(40.0, 40.0)
                .on_drag(|s: &mut S, d: &mut Drag, tx: &mut Tx| match d.phase {
                    Phase::Down => {
                        s.steps += 1;
                        tx.drag_repeat_after(Duration::from_millis(300));
                    }
                    Phase::Move if tx.drag_repeat() => {
                        s.steps += 1;
                        s.repeats += 1;
                        tx.drag_repeat_after(Duration::from_millis(60));
                    }
                    Phase::Move => {}
                    Phase::Up => {
                        s.ups.push(d.cancelled());
                    }
                }),
        )
    }

    #[test]
    fn drag_repeat_after_fires_synthetic_moves_until_release_or_escape() {
        let mut rt = Runtime::new(S::default(), view, (200.0, 100.0), Env::default());
        rt.frame(0.0);

        rt.pointer_down(20.0, 20.0);
        rt.frame(FRAME);
        assert_eq!((rt.state.steps, rt.state.repeats), (1, 0));

        // Before 300 ms, no repeat has fired yet.
        for _ in 0..10 {
            rt.frame(FRAME);
        }
        assert_eq!(rt.state.repeats, 0);

        // Advance past the 300 ms initial delay and two 60 ms repeat intervals.
        for _ in 0..20 {
            rt.frame(FRAME);
        }
        assert!(
            rt.state.repeats >= 3,
            "held press should repeat past initial delay: repeats={}",
            rt.state.repeats
        );
        assert_eq!(rt.state.steps, 1 + rt.state.repeats);

        // Releasing stops further repeats.
        rt.pointer_up(20.0, 20.0);
        rt.frame(FRAME);
        let after_release = rt.state.steps;
        for _ in 0..15 {
            rt.frame(FRAME);
        }
        assert_eq!(rt.state.steps, after_release);
        assert_eq!(rt.state.ups, [false]);

        // Holding again and cancelling with Escape sends a cancelled Up and stops repeats.
        rt.pointer_down(20.0, 20.0);
        rt.frame(FRAME);
        let after_second_down = rt.state.steps;
        plain(&mut rt, Key::Escape);
        for _ in 0..25 {
            rt.frame(FRAME);
        }
        assert_eq!(rt.state.steps, after_second_down);
        assert_eq!(rt.state.ups, [false, true]);
    }
}

mod any_press {
    use super::*;

    #[derive(Default)]
    struct S {
        observed: Vec<(PointerButton, bool)>,
        outside_clicks: usize,
        modal_clicks: usize,
        modal_open: bool,
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        let mut root = col()
            .size(300.0, 200.0)
            .child(el().key("popup").size(100.0, 40.0).on_any_press(
                |s: &mut S, button: PointerButton, p: PointerEvent, _| {
                    let inside = (0.0..=100.0).contains(&p.x) && (0.0..=40.0).contains(&p.y);
                    s.observed.push((button, inside));
                },
            ))
            .child(
                el().key("outside")
                    .role("button")
                    .label("Outside")
                    .size(100.0, 40.0)
                    .on_press(|s: &mut S| s.outside_clicks += 1),
            );

        if s.modal_open {
            root = root.child(
                col()
                    .key("dialog")
                    .role("dialog")
                    .label("Modal")
                    .absolute(0.0, 0.0)
                    .size(300.0, 200.0)
                    .modal(false, |s: &mut S| s.modal_open = false)
                    .child(
                        el().key("modal-btn")
                            .role("button")
                            .label("Inside modal")
                            .size(100.0, 40.0)
                            .on_press(|s: &mut S| s.modal_clicks += 1),
                    ),
            );
        }

        root
    }

    #[test]
    fn on_any_press_observes_outside_click_passively_and_is_skipped_behind_modal() {
        let mut rt = Runtime::new(S::default(), view, (300.0, 200.0), Env::default());
        rt.frame(0.0);

        click(&mut rt, "outside");
        assert_eq!(
            rt.state.observed,
            [(PointerButton::Primary, false)],
            "observer sees outside press coordinates without consuming it"
        );
        assert_eq!(
            rt.state.outside_clicks, 1,
            "the clicked sibling still receives on_press"
        );

        rt.update(|s, _| {
            s.observed.clear();
            s.modal_open = true;
        });
        rt.frame(FRAME);

        click(&mut rt, "modal-btn");
        assert_eq!(rt.state.modal_clicks, 1);
        assert!(
            rt.state.observed.is_empty(),
            "observers behind an active modal are skipped"
        );
    }
}

mod modal_global_and_announce {
    use super::*;

    #[derive(Default)]
    struct S {
        edit: TextEdit,
        app_keys: Vec<String>,
        root_keys: Vec<String>,
        sibling_toast_clicks: usize,
        anchored_toast_clicks: usize,
    }

    fn view(s: &S, _: &mut Cx<S>) -> El {
        col()
            .key("root")
            .size(400.0, 300.0)
            .on_key(|s: &mut S, ev: &KeyEvent, _: &mut Tx| {
                s.root_keys.push(format!("{:?}", ev.key));
                false
            })
            .child(
                col()
                    .key("dialog")
                    .role("dialog")
                    .label("Modal")
                    .size(260.0, 140.0)
                    .modal(false, |_: &mut S| {})
                    .child(
                        text_input(&s.edit, TextStyle::new(14.0, 400.0))
                            .single_line()
                            .key("modal-field")
                            .label("Search")
                            .size(160.0, 24.0)
                            .on_edit(|s: &mut S| &mut s.edit),
                    )
                    .child(el().key("modal-anchor").size(40.0, 20.0)),
            )
            // Sibling raised toast outside ModalScope (opencode-rune layout).
            .child(
                el().key("sibling-toast")
                    .role("group")
                    .label("Sibling toast")
                    .pin(None, None, Some(10.0), Some(10.0))
                    .raise()
                    .size(120.0, 32.0)
                    .child(
                        el().key("sibling-toast-btn")
                            .role("button")
                            .label("Dismiss")
                            .size(80.0, 24.0)
                            .on_press(|s: &mut S| s.sibling_toast_clicks += 1),
                    ),
            )
            // Portal anchored to an element inside the open modal (admitted via anchor_inside).
            .child(
                el().key("anchored-toast")
                    .role("group")
                    .label("Anchored toast")
                    .above("modal-anchor", 8.0)
                    .size(120.0, 32.0)
                    .child(
                        el().key("anchored-toast-btn")
                            .role("button")
                            .label("Undo")
                            .size(80.0, 24.0)
                            .on_press(|s: &mut S| s.anchored_toast_clicks += 1),
                    ),
            )
    }

    #[test]
    fn runtime_on_key_receives_command_k_under_modal_and_focused_text_field() {
        let mut rt = Runtime::new(S::default(), view, (400.0, 300.0), Env::default());
        rt.on_key = Some(|s: &mut S, ev: &KeyEvent, _| {
            if ev.key == Key::Command('k') && ev.mods.cmd {
                s.app_keys.push("cmd+k".into());
                return true;
            }
            false
        });
        rt.frame(0.0);
        focus(&mut rt, "modal-field");
        assert_eq!(focused(&rt), "modal-field(ring)");

        rt.key(KeyEvent {
            key: Key::Command('k'),
            mods: CMD,
        });
        rt.frame(FRAME);
        assert_eq!(
            rt.state.app_keys,
            ["cmd+k"],
            "Runtime::on_key still receives Cmd/Ctrl+K while a modal and its text field are active"
        );
        assert!(
            rt.state.root_keys.is_empty(),
            "El::on_key on the page root behind the modal does not run"
        );
    }

    #[test]
    fn tx_announce_works_under_modal_while_sibling_toast_is_inert_and_anchored_toast_is_live() {
        let mut rt = Runtime::new(S::default(), view, (400.0, 300.0), Env::default());
        rt.frame(0.0);

        rt.update(|_, tx| tx.announce("Saved changes", LiveRegion::Polite));
        rt.frame(FRAME);
        assert_eq!(
            announced(&rt),
            "Saved changes",
            "Tx::announce updates the root status announcer outside modal_mask"
        );

        assert!(
            !has(&rt, "sibling-toast"),
            "sibling raised toast outside ModalScope is hidden from the a11y tree while modal is open"
        );
        click(&mut rt, "sibling-toast-btn");
        assert_eq!(
            rt.state.sibling_toast_clicks, 0,
            "sibling raised toast outside ModalScope is inert to pointer clicks while modal is open"
        );

        assert!(
            has(&rt, "anchored-toast"),
            "toast anchored to a node inside the modal stays in the a11y tree via anchor_inside"
        );
        click(&mut rt, "anchored-toast-btn");
        assert_eq!(
            rt.state.anchored_toast_clicks, 1,
            "toast anchored to a node inside the modal remains clickable"
        );
    }
}
