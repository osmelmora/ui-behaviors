//! The Image cropper story as a person uses it: the keys, a pointer and the buttons on the
//! Playground's stage. The free photo is 800 by 600 pixels drawn at half its size in a viewport of
//! 400 by 300 points, so an arrow moves its crop 2 pixels. The wide one is 4000 by 3000 drawn at a
//! tenth, so an arrow moves 10 pixels, and its crop keeps 16:9 and at least 1600 by 900.

use rune::rune_a11y::{Action, Live};
use rune::rune_json::Value;
use rune::{App, Env, Key, KeyEvent, LiveRegion, Mods, Runtime};

const FRAME: f64 = 0.0;
const FREE: &str = "Free";
const WIDE: &str = "16:9 with a least size";
const MOVE: &str = "cropper/row/crop/move";

struct Stage(Runtime<gallery::Root>);

impl Stage {
    fn open(variant: &str) -> Stage {
        let mut rt = App::new(gallery::spec())
            .playground(gallery::playground())
            .headless_runtime((1240.0, 780.0), Env::new(false, 1.0));
        rt.frame(0.0);
        rt.open_playground("Direct manipulation/Image cropper", Some(variant));
        let mut stage = Stage(rt);
        stage.frames();
        stage
    }

    fn frames(&mut self) {
        for _ in 0..3 {
            self.0.frame(FRAME);
        }
    }

    /// What a screen reader gets for the element keyed `key`.
    fn node(&self, key: &str) -> Value {
        fn find<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
            if v["key"] == key {
                return Some(v);
            }
            v["children"].as_array()?.iter().find_map(|c| find(c, key))
        }
        find(&self.0.accessibility_json(), key)
            .unwrap_or_else(|| panic!("no node keyed {key}"))
            .clone()
    }

    fn name(&self, key: &str) -> String {
        self.node(key)["name"].as_str().unwrap_or_default().into()
    }

    /// The crop the app holds, as its readout says.
    fn held(&self) -> String {
        self.name("held")
    }

    fn focused(&self) -> String {
        let focused = self.0.elements().into_iter().find(|e| e.focused);
        focused.and_then(|e| e.key).unwrap_or_default()
    }

    fn focus(&mut self, key: &'static str) {
        self.0.update(move |_, tx| tx.focus(key, true));
        self.frames();
    }

    /// The element keyed `key`, from the stage's top left corner.
    fn rect(&self, key: &str) -> [f32; 4] {
        let [sx, sy, _, _] = self.0.playground_element("stage").expect("a stage").rect;
        let [x, y, w, h] = self.0.playground_element(key).expect("on the stage").rect;
        [x - sx, y - sy, w, h]
    }

    /// The point `across` and `down` the element keyed `key`, each from 0 to 1, in the window.
    fn at(&self, key: &str, across: f32, down: f32) -> (f32, f32) {
        let [x, y, w, h] = self.0.playground_element(key).expect("on the stage").rect;
        (x + across * w, y + down * h)
    }

    /// The live labels a reader has now, as Rune sets them, with the marker it adds to say the
    /// same words again.
    fn live(&self) -> Vec<(Live, String)> {
        (self.0.accessibility_tree().nodes.into_iter())
            .filter_map(|(_, node)| {
                let live = node.live().filter(|&live| live != Live::Off)?;
                Some((live, node.label()?.to_owned()))
            })
            .collect()
    }

    /// What a reader hears, assertively, while `act` runs: each live label that changed, so the
    /// same words said again count, without Rune's repeat marker.
    fn hears(&mut self, act: impl FnOnce(&mut Stage)) -> Vec<String> {
        let before = self.live();
        act(self);
        let now = self.live();
        (now.into_iter())
            .filter(|node| !before.contains(node))
            .map(|(live, words)| {
                let words = words.trim_end_matches('\u{200B}').to_owned();
                assert_eq!(live, Live::Assertive, "{words}");
                words
            })
            .collect()
    }

    fn key(&mut self, key: Key, shift: bool) {
        self.0.key(KeyEvent {
            key,
            mods: Mods {
                shift,
                ..Mods::default()
            },
        });
        self.frames();
    }

    fn typed(&mut self, text: &str, shift: bool) {
        self.key(Key::Text(text.into()), shift);
    }

    fn click(&mut self, key: &str) {
        assert!(
            self.0.accessibility_action(key, Action::Click, None),
            "{key}"
        );
        self.frames();
    }

    /// A pointer drag from `from` by `by` points, and a release there.
    fn drag(&mut self, from: (f32, f32), by: (f32, f32)) {
        self.press(from);
        self.move_to((from.0 + by.0 / 2.0, from.1 + by.1 / 2.0));
        self.move_to((from.0 + by.0, from.1 + by.1));
        self.0.pointer_up(from.0 + by.0, from.1 + by.1);
        self.frames();
    }

    fn press(&mut self, (x, y): (f32, f32)) {
        self.0.pointer_move(x, y);
        self.0.frame(FRAME);
        self.0.pointer_down(x, y);
        self.frames();
    }

    fn move_to(&mut self, (x, y): (f32, f32)) {
        self.0.pointer_move(x, y);
        self.frames();
    }
}

#[test]
fn the_crop_starts_in_the_middle_and_its_move_handle_comes_first_in_tab_order() {
    let mut s = Stage::open(FREE);
    assert_eq!(s.held(), "640 by 480 at 80, 60, zoom 1.25, upright");
    assert_eq!(s.rect("photo"), [0.0, 0.0, 400.0, 300.0]);
    assert_eq!(s.rect("cropper/row/crop"), [40.0, 30.0, 320.0, 240.0]);
    assert_eq!(
        s.rect(MOVE),
        s.rect("cropper/row/crop"),
        "it fills the crop"
    );
    for (key, role, name) in [
        ("cropper", "group", "Photo"),
        ("cropper/row/crop", "group", "Crop"),
        (MOVE, "button", "Move"),
    ] {
        let node = s.node(key);
        assert_eq!(
            (node["role"].as_str(), node["name"].as_str()),
            (Some(role), Some(name))
        );
    }
    s.focus("before");
    let mut order = Vec::new();
    for _ in 0..9 {
        s.key(Key::Tab, false);
        order.push(s.focused());
    }
    // The zoom, turn and flip buttons are plain buttons, which Tab skips with Full Keyboard
    // Access off, as the other stories' buttons are. +, - and R on a handle zoom and turn.
    let handles = ["move", "nw", "n", "ne", "e", "se", "s", "sw", "w"];
    let expected: Vec<String> = (handles.iter())
        .map(|h| format!("cropper/row/crop/{h}"))
        .collect();
    assert_eq!(order, expected);
}

#[test]
fn arrows_on_the_move_handle_move_the_crop_a_point_of_2_pixels_and_stop_at_the_photos_edge() {
    let mut s = Stage::open(FREE);
    s.focus(MOVE);
    let heard = s.hears(|s| s.key(Key::Right, false));
    assert_eq!(heard, ["Crop moved to 82, 60."]);
    let heard = s.hears(|s| s.key(Key::Down, true));
    assert_eq!(heard, ["Crop moved to 82, 80."]);
    for _ in 0..5 {
        s.key(Key::Left, true);
    }
    assert_eq!(s.held(), "640 by 480 at 0, 80, zoom 1.25, upright");
    s.key(Key::Down, true);
    s.key(Key::Down, true);
    assert_eq!(s.held(), "640 by 480 at 0, 120, zoom 1.25, upright");
    let heard = s.hears(|s| s.key(Key::Down, true));
    assert!(heard.is_empty(), "at the bottom: {heard:?}");
    assert_eq!(s.rect("cropper/row/crop"), [0.0, 60.0, 320.0, 240.0]);
}

#[test]
fn plus_and_minus_zoom_about_the_middle_and_r_turns_the_photo_and_its_step() {
    let mut s = Stage::open(FREE);
    s.focus(MOVE);
    // 1.25 times the zoom of 1.25: 800 by 600 over 1.5625, about the middle at 400, 300.
    let heard = s.hears(|s| s.typed("+", false));
    assert_eq!(heard, ["Crop resized to 512 by 384."]);
    assert!(
        s.held().starts_with("512 by 384 at 144, 108, "),
        "{}",
        s.held()
    );
    s.typed("-", false);
    assert_eq!(s.held(), "640 by 480 at 80, 60, zoom 1.25, upright");
    assert_eq!(s.focused(), MOVE, "the handle keeps focus");
    let heard = s.hears(|s| s.typed("r", false));
    assert_eq!(
        heard,
        ["Photo turned a quarter clockwise. Crop 480 by 640 at 60, 80."]
    );
    assert_eq!(s.held(), "480 by 640 at 60, 80, zoom 1.25, turned 90°");
    // 600 by 800 drawn at 0.375: 225 by 300, and 87.5 points to its left, which the grid of a
    // step, 3 pixels or 1.125 points, takes to 87.75.
    assert_eq!(s.rect("photo"), [87.75, 0.0, 225.0, 300.0]);
    let heard = s.hears(|s| s.key(Key::Right, false));
    assert_eq!(heard, ["Crop moved to 63, 80."]);
    let heard = s.hears(|s| s.key(Key::Right, true));
    assert_eq!(heard, ["Crop moved to 93, 80."], "ten steps of 3 pixels");
    let heard = s.hears(|s| s.typed("R", true));
    assert_eq!(
        heard,
        ["Photo turned a quarter back. Crop 640 by 480 at 80, 27."]
    );
    assert_eq!(s.held(), "640 by 480 at 80, 27, zoom 1.25, upright");
    assert_eq!(s.rect("photo"), [0.0, 0.0, 400.0, 300.0]);
}

#[test]
fn a_drag_resizes_or_moves_the_crop_in_whole_pixels_and_escape_puts_it_back() {
    let mut s = Stage::open(FREE);
    let corner = s.at("cropper/row/crop/se", 0.5, 0.5);
    let heard = s.hears(|s| s.drag(corner, (30.0, 20.0)));
    assert_eq!(heard, ["Crop resized to 700 by 520."]);
    assert_eq!(s.held(), "700 by 520 at 80, 60, zoom 1.14, upright");
    let corner = s.at("cropper/row/crop/se", 0.5, 0.5);
    let heard = s.hears(|s| {
        s.press(corner);
        s.move_to((corner.0 - 25.0, corner.1 - 25.0));
        s.move_to((corner.0 - 50.0, corner.1 - 50.0));
        s.key(Key::Escape, false);
        s.0.pointer_up(corner.0 - 50.0, corner.1 - 50.0);
        s.frames();
    });
    assert!(heard.is_empty(), "{heard:?}");
    assert_eq!(s.held(), "700 by 520 at 80, 60, zoom 1.14, upright");
    let middle = s.at("cropper/row/crop", 0.5, 0.5);
    let heard = s.hears(|s| s.drag(middle, (-20.0, -10.0)));
    assert_eq!(heard, ["Crop moved to 40, 40."]);
    assert_eq!(s.focused(), MOVE, "the press focused the Move handle");
}

#[test]
fn the_wide_crop_keeps_16_9_and_its_least_size() {
    let mut s = Stage::open(WIDE);
    // Four fifths of 4000 by 2250, in the middle.
    assert_eq!(s.held(), "3200 by 1800 at 400, 600, zoom 1.25, upright");
    s.focus("cropper/row/crop/n");
    // Home shrinks it to its least size, 160 by 90 points, about its middle and on its bottom.
    let heard = s.hears(|s| s.key(Key::Home, false));
    assert_eq!(heard, ["Crop resized to 1600 by 900."]);
    assert_eq!(s.held(), "1600 by 900 at 1200, 1500, zoom 2.50, upright");
    // The most zoom is the least size's, so plus changes nothing, and minus goes to 2.
    let heard = s.hears(|s| s.typed("+", false));
    assert!(heard.is_empty(), "{heard:?}");
    let heard = s.hears(|s| s.typed("-", false));
    assert_eq!(heard, ["Crop resized to 2000 by 1125."]);
    assert_eq!(s.held(), "2000 by 1125 at 1000, 1388, zoom 2.00, upright");
    // A drag of a corner keeps 16:9 and stops at the least size, 160 by 90 points.
    let corner = s.at("cropper/row/crop/se", 0.5, 0.5);
    let heard = s.hears(|s| s.drag(corner, (-60.0, 0.0)));
    assert_eq!(heard, ["Crop resized to 1600 by 900."]);
    assert!(
        s.held().starts_with("1600 by 900 at 1000, 13"),
        "{}",
        s.held()
    );
}

#[test]
fn the_buttons_zoom_turn_and_flip_the_photo_and_a_reader_hears_each() {
    let mut s = Stage::open(FREE);
    s.focus(MOVE);
    s.key(Key::Right, false);
    let heard = s.hears(|s| s.click("flip-x"));
    assert_eq!(
        heard,
        ["Photo flipped left to right. Crop 640 by 480 at 78, 60."]
    );
    assert_eq!(
        s.held(),
        "640 by 480 at 78, 60, zoom 1.25, upright, flipped left to right"
    );
    let heard = s.hears(|s| s.click("turn-right"));
    assert_eq!(
        heard,
        ["Photo turned a quarter clockwise. Crop 480 by 640 at 60, 78."]
    );
    assert_eq!(
        s.held(),
        "480 by 640 at 60, 78, zoom 1.25, turned 90°, flipped top to bottom"
    );
    let heard = s.hears(|s| s.click("zoom-in"));
    assert_eq!(heard, ["Crop resized to 384 by 512."]);
    assert!(
        s.held().starts_with("384 by 512 at 108, 142, "),
        "{}",
        s.held()
    );
    s.click("zoom-out");
    s.click("flip-y");
    // A flip top to bottom on the turned photo is one left to right on the upright one, so the
    // two flips undo each other and the crop is back where Right put it.
    s.click("turn-left");
    assert_eq!(s.held(), "640 by 480 at 82, 60, zoom 1.25, upright");
}

#[test]
fn a_turn_during_a_drag_drops_the_drag_so_the_release_keeps_the_turned_crop() {
    let mut s = Stage::open(FREE);
    s.focus(MOVE);
    let (x, y) = s.at(MOVE, 0.5, 0.5);
    s.press((x, y));
    s.move_to((x + 10.0, y));
    s.move_to((x + 20.0, y));
    assert_eq!(
        s.rect("cropper/row/crop"),
        [60.0, 30.0, 320.0, 240.0],
        "the draft"
    );
    s.typed("r", false);
    let turned = "480 by 640 at 60, 80, zoom 1.25, turned 90°";
    assert_eq!(s.held(), turned);
    let heard = s.hears(|s| {
        s.0.pointer_up(x + 20.0, y);
        s.frames();
    });
    assert!(heard.is_empty(), "{heard:?}");
    assert_eq!(s.held(), turned);
    // The next drag starts from the turned crop: 18 pixels right of 60. The drop lands on the
    // grid of a step, 3 pixels from the photo's corner, so 80 down becomes 81.
    let middle = s.at("cropper/row/crop", 0.5, 0.5);
    let heard = s.hears(|s| s.drag(middle, (6.75, 0.0)));
    assert_eq!(heard, ["Crop moved to 78, 81."]);
}

#[test]
fn the_same_words_said_twice_are_heard_twice() {
    let mut s = Stage::open(FREE);
    let say = |s: &mut Stage| {
        s.0.update(|_, tx| tx.announce("Crop resized to 640 by 480.", LiveRegion::Assertive));
        s.frames();
    };
    assert_eq!(s.hears(say), ["Crop resized to 640 by 480."]);
    assert_eq!(s.hears(say), ["Crop resized to 640 by 480."]);
}

#[test]
fn a_drag_of_the_corner_past_the_photo_stops_at_its_edge() {
    let mut s = Stage::open(FREE);
    let corner = s.at("cropper/row/crop/se", 0.5, 0.5);
    let heard = s.hears(|s| s.drag(corner, (80.0, 75.0)));
    assert_eq!(heard, ["Crop resized to 720 by 540."]);
    assert_eq!(s.held(), "720 by 540 at 80, 60, zoom 1.11, upright");
}

#[test]
fn every_handle_leaves_zoom_and_turn_to_the_area_and_a_shortcut_with_a_modifier_does_nothing() {
    let mut s = Stage::open(FREE);
    let start = s.held();
    for handle in ["move", "nw", "n", "ne", "e", "se", "s", "sw", "w"] {
        let key = format!("cropper/row/crop/{handle}");
        s.0.update(|_, tx| tx.focus(key.as_str(), true));
        s.frames();
        assert_eq!(s.focused(), key);
        let alone = Mods::default();
        for mods in [
            Mods { alt: true, ..alone },
            Mods { cmd: true, ..alone },
            Mods {
                ctrl: true,
                ..alone
            },
            Mods {
                logo: true,
                ..alone
            },
        ] {
            for typed in ["+", "-", "r"] {
                s.0.key(KeyEvent {
                    key: Key::Text(typed.into()),
                    mods,
                });
                s.frames();
                assert_eq!(s.held(), start, "{handle} {typed}");
            }
        }
        s.typed("+", true);
        assert!(s.held().starts_with("512 by 384 at 144, 108, "), "{handle}");
        s.typed("-", false);
        assert_eq!(s.held(), start, "{handle}");
        s.typed("r", false);
        assert_eq!(s.held(), "480 by 640 at 60, 80, zoom 1.25, turned 90°");
        s.typed("R", true);
        assert_eq!(s.held(), start, "{handle}");
    }
}
