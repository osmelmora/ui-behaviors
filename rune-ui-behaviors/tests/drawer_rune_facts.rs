use rune::{Cx, Drag, El, Env, Key, KeyEvent, Mods, Phase, Runtime, Tx, col, el, text};

const FRAME: f64 = 1.0 / 60.0;

#[derive(Default)]
struct S {
    shift: f32,
    drags: Vec<(Phase, bool, [f32; 2], f64)>,
    presses: usize,
    keys: Vec<Key>,
    sizes: Vec<[f32; 4]>,
}

fn view(s: &S, _: &mut Cx<S>) -> El {
    let button = el()
        .key("button")
        .role("button")
        .label("Done")
        .focusable(true)
        .size(80.0, 30.0)
        .on_press(|s: &mut S| s.presses += 1);
    let sheet = col()
        .key("sheet")
        .focusable(true)
        .tab_index(-1)
        .pin(Some(0.0), None, Some(0.0), Some(0.0))
        .h(200.0)
        .offset(0.0, s.shift)
        .child(text("Move goal").key("title"))
        .child(button)
        .on_key(|s: &mut S, ev: &KeyEvent, _: &mut Tx| {
            s.keys.push(ev.key.clone());
            false
        })
        .on_layout_tx(|s: &mut S, rect, _: &mut Tx| s.sizes.push(rect))
        .on_drag(|s: &mut S, d: &mut Drag, tx: &mut Tx| {
            s.drags
                .push((d.phase, d.cancelled(), d.window_point(), tx.clock()));
        });
    el().key("root").w_full().h_full().child(sheet)
}

fn runtime(shift: f32) -> Runtime<S> {
    let state = S {
        shift,
        ..S::default()
    };
    let mut rt = Runtime::new(state, view, (400.0, 600.0), Env::default());
    rt.frame(0.0);
    rt.frame(FRAME);
    rt
}

fn center(rt: &Runtime<S>, key: &str) -> (f32, f32) {
    let [x, y, w, h] = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("no element keyed {key:?}"))
        .rect;
    (x + w / 2.0, y + h / 2.0)
}

fn drag(rt: &mut Runtime<S>, (x, y): (f32, f32), dy: f32, steps: usize, interval: f64) {
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(interval);
    for step in 1..=steps {
        rt.pointer_move(x, y + dy * step as f32 / steps as f32);
        rt.frame(interval);
    }
    rt.pointer_up(x, y + dy);
    rt.frame(interval);
}

#[test]
fn a_mouse_drag_on_text_reports_window_points_and_each_frames_clock() {
    let mut rt = runtime(0.0);
    let title = center(&rt, "title");
    drag(&mut rt, title, 60.0, 3, 0.03);
    let phases: Vec<Phase> = rt.state.drags.iter().map(|d| d.0).collect();
    assert_eq!(
        phases,
        [
            Phase::Down,
            Phase::Move,
            Phase::Move,
            Phase::Move,
            Phase::Up
        ]
    );
    let points: Vec<f32> = rt.state.drags.iter().map(|d| d.2[1]).collect();
    assert_eq!(
        points,
        [
            title.1,
            title.1 + 20.0,
            title.1 + 40.0,
            title.1 + 60.0,
            title.1 + 60.0
        ]
    );
    let clocks: Vec<f64> = rt.state.drags.iter().map(|d| d.3).collect();
    for pair in clocks.windows(2) {
        assert!((pair[1] - pair[0] - 0.03).abs() < 1e-9, "{clocks:?}");
    }
}

#[test]
fn a_mouse_drag_that_starts_on_a_button_is_the_buttons_and_reaches_no_surface() {
    let mut rt = runtime(0.0);
    let button = center(&rt, "button");
    drag(&mut rt, button, 60.0, 3, 0.03);
    assert_eq!(rt.state.drags, []);
}

#[test]
fn an_offset_surface_takes_presses_where_it_is_drawn_and_reports_its_laid_out_size() {
    let mut rt = runtime(150.0);
    let [_, y, w, h] = rt.state.sizes[0];
    assert_eq!(
        [y, w, h],
        [400.0, 400.0, 200.0],
        "laid out against the bottom"
    );
    let title = center(&rt, "title");
    assert!(title.1 > 550.0, "drawn 150 points lower: {title:?}");
    drag(&mut rt, title, 20.0, 2, 0.03);
    assert_eq!(rt.state.drags.first().map(|d| d.0), Some(Phase::Down));
    assert_eq!(rt.state.sizes.len(), 1, "an offset is no new layout");
}

#[test]
fn the_escape_that_cancels_a_drag_goes_no_further_and_the_next_one_does() {
    let mut rt = runtime(0.0);
    let title = center(&rt, "title");
    rt.update(|_, tx| tx.focus("sheet", false));
    rt.frame(FRAME);
    rt.pointer_move(title.0, title.1);
    rt.pointer_down(title.0, title.1);
    rt.frame(FRAME);
    rt.pointer_move(title.0, title.1 + 30.0);
    rt.frame(FRAME);
    rt.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    rt.frame(FRAME);
    assert_eq!(
        rt.state.drags.last().map(|d| (d.0, d.1)),
        Some((Phase::Up, true))
    );
    assert_eq!(rt.state.keys, []);
    rt.pointer_up(title.0, title.1 + 30.0);
    rt.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    rt.frame(FRAME);
    assert_eq!(rt.state.keys, [Key::Escape]);
}

#[test]
fn a_press_and_release_without_travel_is_a_down_and_an_up() {
    let mut rt = runtime(0.0);
    let title = center(&rt, "title");
    drag(&mut rt, title, 0.0, 0, 0.03);
    let phases: Vec<(Phase, bool)> = rt.state.drags.iter().map(|d| (d.0, d.1)).collect();
    assert_eq!(phases, [(Phase::Down, false), (Phase::Up, false)]);
}

#[test]
fn right_to_left_an_unmirrored_pin_and_an_offset_stay_physical() {
    fn view(_: &u8, _: &mut Cx<u8>) -> El {
        let pinned = el()
            .key("pinned")
            .size(100.0, 50.0)
            .unmirrored()
            .pin(Some(0.0), Some(0.0), None, None)
            .offset(30.0, 0.0);
        el().key("root")
            .w_full()
            .h_full()
            .dir(rune::Direction::Rtl)
            .child(pinned)
    }
    let mut rt = Runtime::new(0u8, view, (400.0, 600.0), Env::default());
    rt.frame(0.0);
    rt.frame(FRAME);
    let pinned = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("pinned"))
        .map(|e| e.rect);
    assert_eq!(pinned, Some([30.0, 0.0, 100.0, 50.0]));
}
