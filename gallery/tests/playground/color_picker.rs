//! The Color picker story as a person uses it: drags, typed numbers, typed colors and swatches on
//! the Playground's stage. Each change reaches every part, and no part interrupts another.

use gallery::script::{Press, Step};
use rune::rune_a11y::Action;
use rune::rune_json::Value;
use rune::{App, Env, Runtime};

/// Frames take no time here. The stage plays the story's script by itself, from 0.6 seconds after
/// it opens.
const FRAME: f64 = 0.0;
const HSV: &str = "Area and opacity";
const RGB: &str = "Red, green and blue";

struct Stage(Runtime<gallery::Root>);

impl Stage {
    fn open(variant: &str) -> Stage {
        let mut rt = App::new(gallery::spec())
            .playground(gallery::playground())
            .headless_runtime((1240.0, 780.0), Env::new(false, 1.0));
        rt.frame(0.0);
        rt.open_playground("Pickers/Color picker", Some(variant));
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

    /// What each part keyed in `keys` reads as its value.
    fn reads<const N: usize>(&self, keys: [&str; N]) -> [String; N] {
        keys.map(|key| self.node(key)["value"].as_str().unwrap_or_default().into())
    }

    fn checked(&self, key: &str) -> bool {
        let node = self.node(key);
        let states = node["states"].as_array();
        states.is_some_and(|states| states.iter().any(|s| s == "checked"))
    }

    fn focused(&self) -> String {
        let focused = self.0.elements().into_iter().find(|e| e.focused);
        focused.and_then(|e| e.key).unwrap_or_default()
    }

    /// The point `across` and `down` the element keyed `key`, each from 0 to 1.
    fn at(&self, key: &str, across: f32, down: f32) -> (f32, f32) {
        let element = self.0.playground_element(key).expect("on the stage");
        let [x, y, w, h] = element.rect;
        (x + across * w, y + down * h)
    }

    fn press(&mut self, (x, y): (f32, f32)) {
        self.0.pointer_move(x, y);
        self.0.frame(FRAME);
        self.0.pointer_down(x, y);
        self.frames();
    }

    fn drag_to(&mut self, (x, y): (f32, f32)) {
        self.0.pointer_move(x, y);
        self.frames();
    }

    fn release(&mut self, (x, y): (f32, f32)) {
        self.0.pointer_up(x, y);
        self.frames();
    }

    fn step(&mut self, step: Step) {
        self.0.key(step.event());
        self.frames();
    }

    fn key(&mut self, press: Press) {
        self.step(Step::key(press, ""));
    }

    /// Focuses the field keyed `key` and selects its text.
    fn select(&mut self, key: &'static str) {
        self.0.update(move |_, tx| tx.focus(key, true));
        self.frames();
        self.step(Step::key(Press::Text("a"), "").cmd());
    }

    /// Types `text` over what the field keyed `key` holds.
    fn type_over(&mut self, key: &'static str, text: &'static str) {
        self.select(key);
        for at in 0..text.len() {
            self.key(Press::Text(&text[at..=at]));
        }
        assert_eq!(self.reads([key]), [text], "typed");
    }
}

#[test]
fn a_drag_on_the_area_keeps_its_hue_through_black_and_gray_and_saves_once() {
    let mut s = Stage::open(HSV);
    assert_eq!(s.reads(["hue-number", "text"]), ["210", "#528fcc"]);

    s.press(s.at("area", 0.5, 0.5));
    assert_eq!(
        s.reads(["area/thumb", "text"]),
        ["Saturation 50%, Brightness 50%", "#406080"]
    );
    for (across, down, text, name) in [
        (0.5, 1.0, "#000000", "black"),
        (0.0, 0.5, "#808080", "gray"),
        (1.0, 0.0, "#0080ff", "vivid blue"),
    ] {
        s.drag_to(s.at("area", across, down));
        assert_eq!(s.reads(["text"]), [text]);
        assert_eq!(s.name("preview"), name);
        assert_eq!(
            s.reads(["hue/thumb/0", "hue-number"]),
            ["210 degrees", "210"],
            "the hue stays at {text}"
        );
    }
    assert_eq!(s.name("saves"), "0", "the drag is still on");
    s.release(s.at("area", 1.0, 0.0));
    assert_eq!(s.name("saves"), "1");
    assert_eq!(s.reads(["text"]), ["#0080ff"]);
}

#[test]
fn a_drag_on_each_slider_goes_on_while_the_other_parts_follow_and_saves_once() {
    let rows = [
        (RGB, "red", 255.0, "", ["#3382f6", "#6682f6", "#cc82f6"]),
        (RGB, "green", 255.0, "", ["#3b33f6", "#3b66f6", "#3bccf6"]),
        (RGB, "blue", 255.0, "", ["#3b8233", "#3b8266", "#3b82cc"]),
        (
            HSV,
            "hue",
            360.0,
            " degrees",
            ["#b4cc52", "#52cc83", "#b452cc"],
        ),
        (
            HSV,
            "alpha",
            100.0,
            "%",
            ["#528fcc33", "#528fcc66", "#528fcccc"],
        ),
    ];
    for (variant, key, max, unit, texts) in rows {
        let mut s = Stage::open(variant);
        let thumb = format!("{key}/thumb/0");
        let number = format!("{key}-number");
        let toward = |fraction: f32| match variant {
            RGB => 1.0 - fraction,
            _ => fraction,
        };
        s.press(s.at(key, toward(0.1), 0.5));
        for (fraction, text) in [0.2, 0.4, 0.8].into_iter().zip(texts) {
            s.drag_to(s.at(key, toward(fraction), 0.5));
            let value = (f64::from(fraction) * max).round().to_string();
            assert_eq!(
                s.reads([&thumb, &number, "text"]),
                [value.clone() + unit, value, text.into()],
                "{key} at {fraction}"
            );
        }
        assert_eq!(s.name("saves"), "0", "{key}: the drag is still on");
        s.release(s.at(key, toward(0.8), 0.5));
        assert_eq!(s.name("saves"), "1", "{key}");
        assert_eq!(s.focused(), thumb);
    }
}

#[test]
fn typing_a_number_keeps_its_text_and_caret_and_moves_the_others_live() {
    let mut s = Stage::open(RGB);
    s.select("red-number");
    for (typed, red, text) in [
        ("1", "1", "#0182f6"),
        ("2", "12", "#0c82f6"),
        ("0", "120", "#7882f6"),
    ] {
        s.key(Press::Text(typed));
        assert_eq!(
            s.reads(["red-number", "red/thumb/0", "text"]),
            [red, red, text]
        );
    }
    s.key(Press::Escape);
    assert_eq!(
        s.reads(["red-number", "red/thumb/0", "text"]),
        ["59", "59", "#3b82f6"],
        "Escape puts back the red from before the typing"
    );
    assert_eq!(s.name("saves"), "0");

    s.type_over("red-number", "120");
    s.key(Press::Tab);
    assert_eq!(s.name("saves"), "1");
    assert_eq!(s.focused(), "green/thumb/0");

    let mut s = Stage::open(HSV);
    s.type_over("hue-number", "10");
    s.key(Press::Left);
    s.key(Press::Text("2"));
    assert_eq!(
        s.reads(["hue-number", "hue/thumb/0", "text"]),
        ["120", "120 degrees", "#52cc52"],
        "the caret stays between the digits"
    );
}

#[test]
fn a_number_between_the_steps_stays_as_typed_until_the_field_is_left() {
    let mut s = Stage::open(HSV);
    s.type_over("hue-number", "10.6");
    assert_eq!(s.reads(["hue/thumb/0"]), ["11 degrees"]);
    s.key(Press::Tab);
    assert_eq!(s.reads(["hue-number", "hue/thumb/0"]), ["11", "11 degrees"]);
}

#[test]
fn a_typed_color_is_taken_on_enter_and_on_tab_and_other_text_goes_back() {
    let mut s = Stage::open(HSV);
    let parts = ["hue-number", "area/thumb", "alpha-number", "text"];
    let start = ["210", "Saturation 60%, Brightness 80%", "100", "#528fcc"];

    s.type_over("text", "no color");
    s.key(Press::Enter);
    assert_eq!(s.reads(parts), start, "text that is no color goes back");
    s.type_over("text", "teal");
    assert_eq!(s.reads(["hue-number"]), ["210"], "nothing is taken yet");
    s.key(Press::Escape);
    assert_eq!(s.reads(parts), start, "Escape puts the text back");
    assert_eq!(s.focused(), "text");
    assert_eq!(s.name("saves"), "0");

    s.type_over("text", "teal");
    s.key(Press::Enter);
    let teal = ["180", "Saturation 100%, Brightness 50%", "100", "#008080"];
    assert_eq!(s.reads(parts), teal);
    s.type_over("text", "#f008");
    s.key(Press::Tab);
    let red = ["0", "Saturation 100%, Brightness 100%", "53", "#ff000088"];
    assert_eq!(s.reads(parts), red);
    assert_eq!(s.name("preview"), "vivid red, 53% opaque");
    assert_eq!(s.name("saves"), "2");
}

#[test]
fn a_press_on_another_part_takes_the_typed_color_first() {
    for (key, across, down, text) in [
        // Teal's hue, at half the saturation and all the brightness.
        ("area", 0.5, 0.0, "#80ffff"),
        // Teal's saturation and brightness, at 240 degrees.
        ("hue", 2.0 / 3.0, 0.5, "#000080"),
    ] {
        let mut s = Stage::open(HSV);
        s.type_over("text", "teal");
        let at = s.at(key, across, down);
        s.press(at);
        s.release(at);
        assert_eq!(s.reads(["text"]), [text], "{key}");
        assert_eq!(s.name("saves"), "2", "{key}: teal, then the press");
    }
}

#[test]
fn a_screen_readers_steps_take_the_typed_color_and_go_on_from_what_the_part_shows() {
    for key in ["hue/thumb/0", "hue-number"] {
        let mut s = Stage::open(HSV);
        s.type_over("text", "teal");
        // The part still shows 210 degrees. The rest of the color is teal's.
        for (hue, text) in [("211", "#003e80"), ("212", "#003c80")] {
            assert!(s.0.accessibility_action(key, Action::Increment, None));
            s.frames();
            assert_eq!(s.reads(["hue-number", "text"]), [hue, text], "{key}");
            assert_eq!(s.focused(), "text", "{key}: a step moves no focus");
        }
    }
}

#[test]
fn a_screen_readers_step_on_one_part_leaves_half_typed_text_in_another() {
    for part in ["green/thumb/0", "green-number"] {
        let mut s = Stage::open(RGB);
        s.select("red-number");
        s.key(Press::Backspace);
        assert!(s.0.accessibility_action(part, Action::Increment, None));
        s.frames();
        assert_eq!(
            s.reads(["red-number", "green-number", "text"]),
            ["", "131", "#3b83f6"],
            "{part}"
        );
        s.key(Press::Text("7"));
        assert_eq!(s.reads(["red-number", "text"]), ["7", "#0783f6"], "{part}");
    }
}

#[test]
fn a_step_on_the_area_after_typing_moves_one_axis_and_a_press_sets_both() {
    let mut s = Stage::open(HSV);
    s.type_over("text", "teal");
    assert!(s.0.accessibility_action("area/thumb", Action::Increment, None));
    s.frames();
    assert_eq!(
        s.reads(["area/thumb", "hue-number"]),
        ["Saturation 61%, Brightness 50%", "180"],
        "one step from the 60% it showed, at teal's brightness"
    );

    let mut s = Stage::open(HSV);
    s.type_over("text", "teal");
    // The saturation the area shows already, where teal has 100%.
    let at = s.at("area", 0.6, 0.3);
    s.press(at);
    s.release(at);
    assert_eq!(
        s.reads(["area/thumb", "hue-number"]),
        ["Saturation 60%, Brightness 70%", "180"]
    );
}

#[test]
fn a_thumb_pressed_after_typing_still_drags() {
    for (field, typed, start) in [
        ("text", "teal", "180"),
        ("hue-number", "180", "180"),
        ("alpha-number", "50", "210"),
    ] {
        let mut s = Stage::open(HSV);
        s.type_over(field, typed);
        let (x, y) = s.at("hue/thumb/0", 0.5, 0.5);
        let [_, _, track, _] = s.0.playground_element("hue").expect("the track").rect;
        s.press((x, y));
        assert_eq!(s.reads(["hue-number"]), [start], "after {typed}");
        let on = (x + track * 30.0 / 360.0, y);
        s.drag_to(on);
        s.release(on);
        let further = (start.parse::<u32>().expect("degrees") + 30).to_string();
        assert_eq!(
            s.reads(["hue-number"]),
            [further],
            "30 degrees on from {start}"
        );
    }
}

#[test]
fn the_arrows_move_between_swatches_and_space_picks_one() {
    let mut s = Stage::open(RGB);
    let blue = "swatch/5";
    assert_eq!(s.name(blue), "blue");
    assert!(s.checked(blue), "the story starts on it");
    s.select("text");
    s.key(Press::Tab);
    assert_eq!(s.focused(), blue, "Tab enters on the checked one");
    s.key(Press::Left);
    assert_eq!(s.focused(), "swatch/6", "right to left, Left moves on");
    assert_eq!(s.reads(["text"]), ["#3b82f6"], "the arrows pick nothing");
    assert_eq!(s.name("saves"), "0");
    s.key(Press::Space);
    assert_eq!(
        s.reads(["red-number", "green/thumb/0", "blue-number", "text"]),
        ["168", "85", "247", "#a855f7"]
    );
    assert!(s.checked("swatch/6") && !s.checked(blue));
    assert_eq!(s.name("preview"), s.name("swatch/6"));
    assert_eq!(s.name("saves"), "1");

    s.type_over("text", "rgb(239 68 68)");
    s.key(Press::Enter);
    assert!(s.checked("swatch/0"), "a typed color checks its swatch");
    let names: Vec<String> = (0..8).map(|i| s.name(&format!("swatch/{i}"))).collect();
    let mut unique = names.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), 8, "each has its own name: {names:?}");
}
