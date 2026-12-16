//! Rune `0424025` facts an app's color picker depends on, as `ui_behaviors::color_picker` and the
//! gallery's story connect one, and one fact about our own `Slider`:
//! - a `radiogroup` with `no_focus_follows`, for swatches whose arrows pick nothing
//! - when a field hears that a press took its focus, for text typed and not taken yet
//! - `Slider::set_values` on one slider while another one drags

use crate::common;

use common::drive::{FRAME, center, focus, focused, node, plain, rect, space, states};
use rune::{
    Cx, Drag, El, Env, Key, KeyEvent, Phase, Runtime, TextEdit, TextStyle, Tx, col, el, row,
    text_input,
};
use rune_ui_behaviors::{Slider, SliderState, lens};
use ui_behaviors::slider::Grid;
use ui_behaviors::{LayoutDirection, Slider as Model};

mod swatches {
    use super::*;

    const NAMES: [&str; 3] = ["Red", "Green", "Blue"];

    struct Swatches {
        follows: bool,
        picked: usize,
        presses: Vec<&'static str>,
    }

    fn view(s: &Swatches, _: &mut Cx<Swatches>) -> El {
        let swatch = |(i, name): (usize, &'static str)| {
            el().key(name)
                .role("radio")
                .label(name)
                .size(24.0, 24.0)
                .checked(s.picked == i)
                .focusable(true)
                .focus_selected(s.picked == i)
                .on_key(|_: &mut Swatches, _: &KeyEvent, _: &mut Tx| false)
                .on_press(move |s: &mut Swatches| {
                    s.picked = i;
                    s.presses.push(name);
                })
        };
        let group = row()
            .key("swatches")
            .role("radiogroup")
            .label("Swatches")
            .focus_group()
            .children(NAMES.into_iter().enumerate().map(swatch));
        col()
            .child(common::drive::button("before").on_press(|_: &mut Swatches| {}))
            .child(match s.follows {
                true => group,
                false => group.no_focus_follows(),
            })
    }

    fn runtime(follows: bool) -> Runtime<Swatches> {
        let s = Swatches {
            follows,
            picked: 1,
            presses: Vec::new(),
        };
        let mut rt = Runtime::new(s, view, (300.0, 120.0), Env::default());
        rt.set_full_keyboard_access(true);
        rt.frame(0.0);
        rt.frame(FRAME);
        focus(&mut rt, "before");
        plain(&mut rt, Key::Tab);
        assert_eq!(focused(&rt), "Green(ring)", "Tab enters on the checked one");
        rt
    }

    /// Where each key leaves focus.
    fn walk(rt: &mut Runtime<Swatches>) -> Vec<String> {
        [Key::Right, Key::Right, Key::Left, Key::Home, Key::End]
            .map(|key| {
                plain(rt, key);
                focused(rt)
            })
            .to_vec()
    }

    const WALK: [&str; 5] = [
        "Blue(ring)",
        "Red(ring)",
        "Blue(ring)",
        "Red(ring)",
        "Blue(ring)",
    ];

    #[test]
    fn with_no_focus_follows_the_keys_move_focus_round_and_press_nothing_and_space_presses() {
        let mut rt = runtime(false);
        assert_eq!(walk(&mut rt), WALK);
        assert!(rt.state.presses.is_empty(), "{:?}", rt.state.presses);
        assert!(states(&node(&rt, "Green")).contains(&"checked"));
        space(&mut rt);
        assert_eq!(rt.state.presses, ["Blue"]);
        assert!(states(&node(&rt, "Blue")).contains(&"checked"));
    }

    #[test]
    fn without_it_each_key_presses_the_radio_it_lands_on() {
        let mut rt = runtime(true);
        assert_eq!(walk(&mut rt), WALK);
        assert_eq!(rt.state.presses, ["Blue", "Red", "Blue", "Red", "Blue"]);
    }
}

mod a_press_beside_a_field {
    use super::*;

    #[derive(Default)]
    struct App {
        text: TextEdit,
        log: Vec<&'static str>,
    }

    fn dragged(key: &'static str) -> El {
        el().key(key)
            .size(100.0, 24.0)
            .on_drag(|s: &mut App, d: &mut Drag, _: &mut Tx| {
                if d.phase == Phase::Down {
                    s.log.push("down");
                }
            })
    }

    fn view(s: &App, _: &mut Cx<App>) -> El {
        let field = text_input(&s.text, TextStyle::new(14.0, 400.0))
            .single_line()
            .key("field")
            .label("Color")
            .size(100.0, 24.0)
            .on_edit(|s: &mut App| &mut s.text)
            .on_focus_change(|s: &mut App, focused, _: &mut Tx| {
                s.log.push(if focused { "focus" } else { "blur" });
            });
        col()
            .child(field)
            .child(dragged("track"))
            .child(
                dragged("thumb")
                    .focusable(true)
                    .on_key(|_: &mut App, _: &KeyEvent, _: &mut Tx| false),
            )
            .child(dragged("area").preserve_focus_on_press(true).on_drag(
                |s: &mut App, d: &mut Drag, tx: &mut Tx| {
                    if d.phase == Phase::Down {
                        s.log.push("down");
                        tx.focus("thumb", false);
                    }
                },
            ))
    }

    #[test]
    fn blurs_it_before_the_down_on_a_slider_and_after_the_down_on_an_area() {
        for (key, heard) in [
            ("track", ["blur", "down"]),
            ("thumb", ["blur", "down"]),
            ("area", ["down", "blur"]),
        ] {
            let mut rt = Runtime::new(App::default(), view, (300.0, 200.0), Env::default());
            rt.frame(0.0);
            focus(&mut rt, "field");
            rt.state.log.clear();
            let (x, y) = center(&rt, key);
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
            rt.frame(FRAME);
            rt.frame(FRAME);
            assert_eq!(rt.state.log, heard, "{key}");
        }
    }
}

mod sliders {
    use super::*;

    const TRACK: f32 = 200.0;

    struct App {
        first: SliderState,
        second: SliderState,
        /// The first slider's change handler writes the first one too.
        writes_itself: bool,
        commits: usize,
    }

    fn state(value: f64) -> SliderState {
        let grid = Grid::new(0.0, 100.0, 1.0).unwrap();
        SliderState::new(Model::new(grid, [value]).unwrap())
    }

    fn second() -> Slider<App> {
        Slider::new("second", lens!(App => second))
    }

    fn first() -> Slider<App> {
        Slider::new("first", lens!(App => first))
            .on_change(|s: &mut App, change, _| {
                second().set_values(s, [100.0 - change.value()]).unwrap();
                if s.writes_itself {
                    first().set_values(s, [change.value()]).unwrap();
                }
            })
            .on_commit(|s: &mut App, _, _| s.commits += 1)
    }

    fn view(s: &App, cx: &mut Cx<App>) -> El {
        let track = || el().size(TRACK, 24.0);
        let ltr = LayoutDirection::LeftToRight;
        col()
            .padding(20.0)
            .child(first().view(s, cx, "First", ltr, track()))
            .child(second().view(s, cx, "Second", ltr, track()))
    }

    /// The two values after a press at 20 and drags to 40, 60 and 80, then the commits.
    fn drag(writes_itself: bool) -> (Vec<[f64; 2]>, usize) {
        let s = App {
            first: state(0.0),
            second: state(0.0),
            writes_itself,
            commits: 0,
        };
        let mut rt = Runtime::new(s, view, (300.0, 120.0), Env::default());
        rt.frame(0.0);
        rt.frame(FRAME);
        let [left, top, _, height] = rect(&rt, "first");
        let at = |value: f32| (left + value / 100.0 * TRACK, top + height / 2.0);
        let mut seen = Vec::new();
        for value in [20.0, 40.0, 60.0, 80.0] {
            let (x, y) = at(value);
            rt.pointer_move(x, y);
            if value == 20.0 {
                rt.pointer_down(x, y);
            }
            rt.frame(FRAME);
            seen.push([&rt.state.first, &rt.state.second].map(|s| s.model().values()[0]));
        }
        let (x, y) = at(80.0);
        rt.pointer_up(x, y);
        rt.frame(FRAME);
        (seen, rt.state.commits)
    }

    #[test]
    fn writing_another_slider_in_a_change_handler_leaves_the_drag_going() {
        let follows = vec![[20.0, 80.0], [40.0, 60.0], [60.0, 40.0], [80.0, 20.0]];
        assert_eq!(drag(false), (follows, 1));
    }

    #[test]
    fn writing_the_dragged_slider_itself_ends_the_drag_with_no_commit() {
        assert_eq!(drag(true), (vec![[20.0, 80.0]; 4], 0));
    }
}
