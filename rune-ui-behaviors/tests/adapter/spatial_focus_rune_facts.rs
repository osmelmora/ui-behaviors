use crate::common;

use common::drive::{FRAME, SHIFT, focus, focused, node, plain, rect};
use rune::{
    Cx, El, ElementInfo, Env, GrowthSpec, Key, KeyEvent, Mods, Runtime, ScrollSpec, TextEdit,
    TextStyle, Tx, col, el, row, text, text_input,
};

/// The facts about focus, disabled items, the default button and an item moved to another parent
/// are in `toolbar_rune_facts`.
#[derive(Default)]
struct Rig {
    log: Vec<String>,
    read: Vec<(String, ElementInfo)>,
    field: TextEdit,
    offset: f32,
    scale: f32,
}

fn key(code: Key) -> KeyEvent {
    KeyEvent {
        key: code,
        mods: Mods::default(),
    }
}

fn button(key: &'static str) -> El {
    el().key(key)
        .role("button")
        .label(key)
        .focusable(true)
        .size(60.0, 24.0)
}

fn run(rig: Rig, view: fn(&Rig, &mut Cx<Rig>) -> El) -> Runtime<Rig> {
    let mut rt = Runtime::new(rig, view, (400.0, 300.0), Env::default());
    rt.frame(0.0);
    rt
}

fn read(rt: &mut Runtime<Rig>) {
    rt.update(|_, tx| {
        tx.read_elements(|s: &mut Rig, elements: &[ElementInfo], _: &mut Tx| {
            s.read = (elements.iter())
                .filter_map(|e| Some((e.key.clone()?, e.clone())))
                .collect();
        });
    });
}

fn element<'a>(s: &'a Rig, key: &str) -> Option<&'a ElementInfo> {
    (s.read.iter()).find_map(|(k, e)| (k == key).then_some(e))
}

fn placed(s: &Rig, _: &mut Cx<Rig>) -> El {
    el().size(300.0, 200.0)
        .child(button("plain").absolute(20.0, 10.0))
        .child(button("shifted").absolute(20.0, 50.0).offset(s.offset, 0.0))
        .child(
            button("scaled")
                .absolute(100.0, 100.0)
                .scale(s.scale)
                .origin(0.0, 0.0),
        )
}

#[test]
fn a_read_element_s_rect_has_its_offset_and_scale_and_its_target_has_neither() {
    let mut rt = run(
        Rig {
            offset: 100.0,
            scale: 2.0,
            ..Rig::default()
        },
        placed,
    );
    read(&mut rt);
    let rects = |key| {
        let e = element(&rt.state, key).expect(key);
        (e.rect, e.target)
    };
    let laid = [20.0, 10.0, 60.0, 24.0];
    assert_eq!(rects("plain"), (laid, laid));
    assert_eq!(
        rects("shifted"),
        ([120.0, 50.0, 60.0, 24.0], [20.0, 50.0, 60.0, 24.0])
    );
    assert_eq!(
        rects("scaled"),
        ([100.0, 100.0, 120.0, 48.0], [100.0, 100.0, 60.0, 24.0])
    );
}

/// Each button's Right focuses the next one from the elements it reads, as the adapter does.
fn chained(_: &Rig, _: &mut Cx<Rig>) -> El {
    let button = |on: &'static str, next: &'static str| {
        button(on).on_key(move |s: &mut Rig, ev: &KeyEvent, tx: &mut Tx| {
            s.log.push(format!("{on} {:?}", ev.key));
            tx.read_elements(move |s: &mut Rig, _: &[ElementInfo], tx: &mut Tx| {
                s.log.push(format!("{on} read"));
                tx.focus(next, true);
                tx.scroll_into_view(next);
            });
            true
        })
    };
    col()
        .key("scroller")
        .size(100.0, 40.0)
        .scroll(ScrollSpec::default())
        .child(button("a", "b").mb(100.0))
        .child(button("b", "c").mb(100.0))
        .child(button("c", "a"))
}

#[test]
fn a_read_runs_before_the_next_key_and_the_focus_it_asks_for_takes_that_key_with_no_frame_between()
{
    let mut rt = run(Rig::default(), chained);
    focus(&mut rt, "a");
    rt.key(key(Key::Right));
    rt.key(key(Key::Right));
    rt.frame(FRAME);
    assert_eq!(rt.state.log, ["a Right", "a read", "b Right", "b read"]);
    rt.frame(FRAME);
    assert_eq!(focused(&rt), "c(ring)");
    let (c, scroller) = (rect(&rt, "c"), rect(&rt, "scroller"));
    assert!(
        c[1] >= scroller[1] && c[1] + c[3] <= scroller[1] + scroller[3],
        "{c:?} in {scroller:?}"
    );
}

fn tall(_: &Rig, _: &mut Cx<Rig>) -> El {
    col()
        .key("scroller")
        .size(100.0, 100.0)
        .scroll(ScrollSpec::default())
        .child(button("a").mt(100.0))
        .child(el().size(60.0, 400.0).min_h(400.0))
}

#[test]
fn an_arrow_nobody_takes_on_a_button_scrolls_nothing_and_end_scrolls() {
    let mut rt = run(Rig::default(), tall);
    focus(&mut rt, "a");
    rt.update(|_, tx| tx.scroll_to_instant("scroller", 0.0, 50.0));
    rt.frame(FRAME);
    let before = rect(&rt, "a");
    assert_eq!(before[1], 50.0);
    for arrow in [Key::Up, Key::Down, Key::Left, Key::Right] {
        plain(&mut rt, arrow);
        for _ in 0..30 {
            rt.frame(FRAME);
        }
        assert_eq!(rect(&rt, "a"), before);
    }
    plain(&mut rt, Key::End);
    for _ in 0..60 {
        rt.frame(FRAME);
    }
    assert!(rect(&rt, "a")[1] < before[1], "End scrolls to the bottom");
}

fn nested(s: &Rig, _: &mut Cx<Rig>) -> El {
    let logs = |at: &'static str| {
        move |s: &mut Rig, ev: &KeyEvent, tx: &mut Tx| {
            let focused = tx.focused().unwrap_or("nothing");
            s.log.push(format!("{at} {:?} on {focused}", ev.key));
            false
        }
    };
    let slider = el()
        .key("slider")
        .role("slider")
        .label("Volume")
        .focusable(true)
        .size(40.0, 10.0)
        .range_value(3.0, 0.0, 10.0)
        .on_step(|s: &mut Rig, by, _: &mut Tx| s.log.push(format!("step {by}")));
    let field = text_input(&s.field, TextStyle::new(14.0, 400.0))
        .single_line()
        .key("field")
        .size(40.0, 20.0)
        .on_edit(|s: &mut Rig| &mut s.field);
    col()
        .child(
            button("item")
                .size(100.0, 80.0)
                .on_key(logs("item"))
                .child(slider)
                .child(field),
        )
        .on_key(logs("page"))
}

fn heard(rt: &mut Runtime<Rig>, on: &'static str) -> Vec<String> {
    focus(rt, on);
    rt.state.log.clear();
    plain(rt, Key::Right);
    std::mem::take(&mut rt.state.log)
}

#[test]
fn an_item_hears_a_nested_slider_s_arrow_before_the_slider_steps_and_focused_names_the_slider() {
    let mut rt = run(Rig::default(), nested);
    assert_eq!(
        heard(&mut rt, "item"),
        ["item Right on item", "page Right on item"]
    );
    assert_eq!(
        heard(&mut rt, "slider"),
        ["item Right on slider", "page Right on slider", "step 1"]
    );
}

#[test]
fn no_key_handler_around_a_focused_text_field_hears_its_arrows() {
    let mut rt = run(Rig::default(), nested);
    assert!(heard(&mut rt, "field").is_empty());
}

fn chain(_: &Rig, _: &mut Cx<Rig>) -> El {
    button("a")
        .on_key(|s: &mut Rig, ev: &KeyEvent, _: &mut Tx| {
            s.log.push("set first".into());
            ev.mods.shift
        })
        .chain_on_key(|s: &mut Rig, _: &KeyEvent, _: &mut Tx| {
            s.log.push("chained".into());
            true
        })
        .on_focus_change(|s: &mut Rig, now, _: &mut Tx| s.log.push(format!("set first {now}")))
        .chain_on_focus_change(|s: &mut Rig, now, _: &mut Tx| s.log.push(format!("chained {now}")))
}

#[test]
fn a_chained_handler_hears_a_key_the_first_one_left_and_both_hear_focus() {
    let mut rt = run(Rig::default(), chain);
    focus(&mut rt, "a");
    let log = |rt: &mut Runtime<Rig>| std::mem::take(&mut rt.state.log);
    assert_eq!(log(&mut rt), ["set first true", "chained true"]);
    plain(&mut rt, Key::Right);
    assert_eq!(log(&mut rt), ["set first", "chained"]);
    common::drive::key(&mut rt, Key::Right, SHIFT);
    assert_eq!(log(&mut rt), ["set first"]);
}

const ROWS: usize = 200;

fn listed(_: &Rig, _: &mut Cx<Rig>) -> El {
    let stack = col()
        .key("rows")
        .growth(GrowthSpec::default())
        .virtual_rows(
            ROWS,
            24.0,
            |_: &Rig, i| format!("row-{i}").into(),
            |_: &Rig, i| {
                el().h(24.0).child(
                    el().key(format!("item-{i}"))
                        .role("button")
                        .label(format!("Item {i}"))
                        .focusable(true)
                        .size(60.0, 24.0),
                )
            },
        );
    let plain = col()
        .key("plain")
        .size(100.0, 100.0)
        .scroll(ScrollSpec::default())
        .child(button("shown").mb(400.0))
        .child(button("below"))
        .child(button("hidden").hidden(true))
        .child(button("inert").inert());
    let list = col()
        .key("list")
        .size(100.0, 100.0)
        .scroll(ScrollSpec::default())
        .child(stack);
    col().child(plain).child(list)
}

#[test]
fn a_read_has_an_item_scrolled_out_of_view_and_no_row_a_virtual_list_has_not_built() {
    let mut rt = run(Rig::default(), listed);
    read(&mut rt);
    let below = element(&rt.state, "below").expect("scrolled out, and listed");
    assert_eq!(below.rect, [0.0, 424.0, 60.0, 24.0]);
    assert_eq!(below.visible[3], 0.0);
    assert!(below.focusable);
    assert!(element(&rt.state, "item-0").is_some_and(|e| e.focusable));
    assert!(element(&rt.state, "item-199").is_none());
}

#[test]
fn a_read_lists_no_hidden_item_as_focusable_nor_an_inert_one() {
    let mut rt = run(Rig::default(), listed);
    read(&mut rt);
    let focusable = |key| element(&rt.state, key).is_some_and(|e| e.focusable);
    assert!(focusable("shown"));
    assert!(!focusable("hidden"));
    assert!(!focusable("inert"));
}

#[test]
fn a_layout_read_has_no_size_for_a_hidden_element_and_takes_an_inert_one_for_drawn() {
    fn view(_: &Rig, _: &mut Cx<Rig>) -> El {
        let size = |key| rune::memo::layout_with(key, |[_, _, w, h]| [w, h]);
        let read = ["shown", "hidden", "inside", "inert", "nowhere"].map(size);
        col()
            .child(button("shown"))
            .child(button("hidden").hidden(true))
            .child(col().hidden(true).child(button("inside")))
            .child(button("inert").inert())
            .child(text(format!("{read:?}")).key("read"))
    }
    let rt = run(Rig::default(), view);
    let read = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("read"));
    let drawn = Some([60.0, 24.0]);
    let none = Some([0.0, 0.0]);
    assert_eq!(
        read.and_then(|e| e.text),
        Some(format!("{:?}", [drawn, none, none, drawn, None]))
    );
}

#[test]
fn a_reveal_finds_an_element_drawn_away_by_its_offset_down_the_page_and_not_across_it() {
    fn down(_: &Rig, _: &mut Cx<Rig>) -> El {
        let scroller = col()
            .size(100.0, 100.0)
            .scroll(ScrollSpec::default())
            .child(button("a").offset(0.0, 300.0))
            .child(el().size(60.0, 600.0).min_h(600.0));
        col().child(scroller)
    }
    fn across(_: &Rig, _: &mut Cx<Rig>) -> El {
        let scroller = row()
            .size(100.0, 100.0)
            .scroll_x()
            .child(button("a").offset(300.0, 0.0))
            .child(el().size(600.0, 60.0).min_w(600.0));
        col().child(scroller)
    }
    let seen = [(down as fn(&Rig, &mut Cx<Rig>) -> El, 3), (across, 2)].map(|(view, size)| {
        let mut rt = run(Rig::default(), view);
        read(&mut rt);
        let before = element(&rt.state, "a").expect("a").visible[size];
        rt.update(|_, tx| tx.scroll_into_view("a"));
        for _ in 0..60 {
            rt.frame(FRAME);
        }
        read(&mut rt);
        (before, element(&rt.state, "a").expect("a").visible[size])
    });
    assert_eq!(seen, [(0.0, 24.0), (0.0, 0.0)]);
}

#[test]
fn a_group_that_scrolls_itself_reads_as_a_scroll_view_and_one_around_it_as_a_group() {
    fn view(_: &Rig, _: &mut Cx<Rig>) -> El {
        let scrolls = || {
            col()
                .size(100.0, 50.0)
                .scroll(ScrollSpec::default())
                .child(el().size(60.0, 400.0).min_h(400.0))
        };
        col()
            .child(scrolls().key("itself").role("group").label("Notes"))
            .child(
                el().key("around")
                    .role("group")
                    .label("Notes")
                    .child(scrolls()),
            )
    }
    let rt = run(Rig::default(), view);
    let read = |key| {
        let node = node(&rt, key);
        (node["role"].clone(), node["name"].clone())
    };
    assert_eq!(read("itself"), ("scroll-view".into(), "Notes".into()));
    assert_eq!(read("around"), ("group".into(), "Notes".into()));
}

#[test]
fn enter_presses_an_aria_disabled_button_only_when_it_opts_in() {
    fn view<const OPTS_IN: bool>(_: &Rig, _: &mut Cx<Rig>) -> El {
        button("a")
            .aria_disabled(true)
            .aria_disabled_pressable(OPTS_IN)
            .press_on_return()
            .on_press(|s: &mut Rig| s.log.push("pressed".into()))
    }
    let pressed = |mut rt: Runtime<Rig>| {
        focus(&mut rt, "a");
        plain(&mut rt, Key::Enter);
        std::mem::take(&mut rt.state.log)
    };
    assert!(pressed(run(Rig::default(), view::<false>)).is_empty());
    assert_eq!(pressed(run(Rig::default(), view::<true>)), ["pressed"]);
}

#[test]
fn a_viewport_between_two_pixels_cuts_an_item_at_its_edge_by_less_than_a_point() {
    fn view(s: &Rig, _: &mut Cx<Rig>) -> El {
        let viewport = col()
            .size(100.0, 50.0)
            .scroll(ScrollSpec::default())
            .child(button("a"))
            .child(el().size(60.0, 400.0).min_h(400.0));
        col().child(el().h(s.offset)).child(viewport)
    }
    let cuts = [0.0, 0.3, 0.5, 0.7].map(|offset| {
        let rig = Rig {
            offset,
            ..Rig::default()
        };
        let mut rt = run(rig, view);
        read(&mut rt);
        let a = element(&rt.state, "a").expect("a");
        a.visible[1] - a.rect[1]
    });
    assert_eq!(cuts[0], 0.0);
    assert!(cuts.iter().all(|cut| (0.0..1.0).contains(cut)), "{cuts:?}");
    assert!(cuts.iter().any(|cut| *cut > 0.0), "{cuts:?}");
}
