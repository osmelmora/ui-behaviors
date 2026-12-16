use ui_behaviors::color::{Color, Space};
use ui_behaviors::color_picker::{Channel, ColorPicker};

const SPACES: [Space; 4] = [Space::Hsv, Space::Hsl, Space::Srgb, Space::Oklch];

const CHANNELS: [Channel; 9] = [
    Channel::Hue,
    Channel::Saturation,
    Channel::Brightness,
    Channel::Lightness,
    Channel::Chroma,
    Channel::Red,
    Channel::Green,
    Channel::Blue,
    Channel::Alpha,
];

fn color(text: &str) -> Color {
    Color::parse(text).unwrap_or_else(|| panic!("{text} isn't a color"))
}

fn picker(space: Space, text: &str) -> ColorPicker {
    ColorPicker::new(space, color(text))
}

fn hex(picker: &ColorPicker) -> String {
    picker.value().hex()
}

/// Every channel the picker's space has, in the order of `CHANNELS`.
fn reading(picker: &ColorPicker) -> Vec<f64> {
    CHANNELS.iter().filter_map(|&c| picker.channel(c)).collect()
}

#[test]
fn each_space_has_its_channels_in_the_units_people_read() {
    for (space, expected) in [
        (
            Space::Hsv,
            "Hue 360 1, Saturation 100 1, Brightness 100 1, Alpha 100 1",
        ),
        (
            Space::Hsl,
            "Hue 360 1, Saturation 100 1, Lightness 100 1, Alpha 100 1",
        ),
        (
            Space::Srgb,
            "Red 255 1, Green 255 1, Blue 255 1, Alpha 100 1",
        ),
        (
            Space::Oklch,
            "Lightness 100 0.1, Chroma 0.4 0.001, Hue 360 1, Alpha 100 1",
        ),
    ] {
        let mut listed = space.channels().to_vec();
        listed.push(Channel::Alpha);
        let words: Vec<String> = listed
            .iter()
            .map(|channel| {
                let grid = channel.grid(space).unwrap();
                assert_eq!((grid.min(), grid.end()), (0.0, grid.max()));
                format!("{} {} {}", channel.label(), grid.max(), grid.step())
            })
            .collect();
        assert_eq!(words.join(", "), expected);
        for channel in CHANNELS {
            let mut picker = ColorPicker::new(space, color("#3b82f6"));
            let has = listed.contains(&channel);
            assert_eq!(channel.grid(space).is_some(), has, "{space:?} {channel:?}");
            assert_eq!(picker.channel(channel).is_some(), has);
            assert_eq!(picker.words(channel).is_some(), has);
            assert_eq!(picker.set_channel(channel, 7.0), has);
        }
    }
}

#[test]
fn channels_read_and_speak_the_color() {
    for (space, text, values, words) in [
        (
            Space::Hsv,
            "#3b82f6",
            vec![217.0, 76.0, 96.0, 100.0],
            "217 degrees, 76%, 96%, 100%",
        ),
        (
            Space::Hsl,
            "#3b82f680",
            vec![217.0, 91.0, 60.0, 50.0],
            "217 degrees, 91%, 60%, 50%",
        ),
        (
            Space::Srgb,
            "#3b82f6",
            vec![59.0, 130.0, 246.0, 100.0],
            "59, 130, 246, 100%",
        ),
        (
            Space::Oklch,
            "oklch(0.7 0.1 150)",
            vec![150.0, 70.0, 0.1, 100.0],
            "150 degrees, 70%, 0.1, 100%",
        ),
        (
            Space::Oklch,
            "oklch(0.6284 0.0996 150.4)",
            vec![150.0, 62.8, 0.1, 100.0],
            "150 degrees, 62.8%, 0.1, 100%",
        ),
    ] {
        let picker = picker(space, text);
        assert_eq!(reading(&picker), values, "{text} in {space:?}");
        let said: Vec<String> = CHANNELS.iter().filter_map(|&c| picker.words(c)).collect();
        assert_eq!(said.join(", "), words, "{text} in {space:?}");
    }
}

/// vercel's test of the same trip, with an app that passes back the hex it saved.
#[test]
fn the_hue_survives_a_trip_through_gray_and_black() {
    let mut picker = picker(Space::Hsv, "#bf8040");
    picker.set_channel(Channel::Saturation, 0.0);
    let gray = picker.settle().unwrap().hex();
    assert_eq!(gray, "#bfbfbf");
    picker.set_value(color(&gray));
    assert_eq!(picker.channel(Channel::Hue), Some(30.0));
    picker.set_channel(Channel::Saturation, 100.0);
    assert_eq!(hex(&picker), "#bf6000");

    picker.set_channel(Channel::Brightness, 0.0);
    let black = picker.settle().unwrap().hex();
    assert_eq!(black, "#000000");
    picker.set_value(color(&black));
    picker.set_channel(Channel::Brightness, 75.0);
    assert_eq!(hex(&picker), "#bf6000");
}

#[test]
fn the_hue_survives_white_in_oklch() {
    let mut picker = picker(Space::Oklch, "oklch(0.7 0.1 150)");
    picker.set_channel(Channel::Lightness, 100.0);
    assert_eq!(picker.settle().unwrap().hex(), "#ffffff");
    assert_eq!(picker.channel(Channel::Hue), Some(150.0));
}

#[test]
fn picking_the_gray_the_picker_shows_keeps_its_hue() {
    let mut picker = picker(Space::Hsv, "#bf8040");
    picker.set_channel(Channel::Brightness, 0.0);
    picker.settle();
    for black in ["#000000", "black", "oklch(0 0 0)"] {
        assert!(!picker.pick(color(black)), "{black}");
    }
    assert_eq!(picker.settle(), None);
    assert_eq!(picker.channel(Channel::Hue), Some(30.0));
    assert!(picker.pick(color("#010101")));
}

#[test]
fn a_part_that_writes_what_it_shows_changes_nothing() {
    // Its hue is 217.22, which the parts show as 217.
    let mut picker = picker(Space::Hsv, "#3b82f6");
    let before = picker;
    for channel in [
        Channel::Hue,
        Channel::Saturation,
        Channel::Brightness,
        Channel::Alpha,
    ] {
        let shown = picker.channel(channel).unwrap();
        assert!(!picker.set_channel(channel, shown), "{channel:?}");
    }
    assert_eq!(picker, before);
}

#[test]
fn going_back_to_where_a_gesture_began_puts_back_the_exact_color() {
    let mut picker = picker(Space::Hsv, "#3b82f6");
    let before = picker;
    assert!(picker.set_channel(Channel::Hue, 230.0));
    assert_ne!(hex(&picker), "#3b82f6");
    assert!(picker.set_channel(Channel::Hue, 217.0));
    assert_eq!(picker, before);
    assert_eq!(picker.settle(), None);
}

#[test]
fn a_gesture_settles_once_with_the_value_it_left() {
    let mut picker = picker(Space::Srgb, "#000000");
    for red in [10.0, 20.0, 30.0] {
        assert!(picker.set_channel(Channel::Red, red));
    }
    assert_eq!(picker.settle().map(Color::hex).as_deref(), Some("#1e0000"));
    assert_eq!(picker.settle(), None);
    assert!(picker.pick(color("rebeccapurple")));
    assert_eq!(picker.settle().map(Color::hex).as_deref(), Some("#663399"));
}

#[test]
fn a_hue_moved_on_a_gray_is_a_change_though_its_hex_stays() {
    let mut picker = picker(Space::Hsv, "gray");
    assert!(picker.set_channel(Channel::Hue, 210.0));
    let settled = picker.settle().unwrap();
    assert_eq!(
        (settled.hex().as_str(), settled.coords()[0]),
        ("#808080", 210.0)
    );
}

#[test]
fn the_app_sets_the_value_and_hears_nothing() {
    let mut picker = picker(Space::Hsv, "#3b82f6");
    picker.set_value(color("#ff0000"));
    assert_eq!(hex(&picker), "#ff0000");
    assert_eq!(picker.settle(), None);
}

#[test]
fn an_app_that_passes_its_value_back_during_a_drag_still_hears_it_settle() {
    let mut picker = picker(Space::Hsv, "#3b82f6");
    for hue in [218.0, 219.0, 220.0] {
        picker.set_channel(Channel::Hue, hue);
        let saved = hex(&picker);
        picker.set_value(color(&saved));
        assert_eq!(picker.channel(Channel::Hue), Some(hue));
    }
    assert!(picker.settle().is_some());
}

#[test]
fn in_oklch_the_value_stays_in_srgb_and_the_color_moves_there_when_the_gesture_ends() {
    let mut picker = picker(Space::Oklch, "oklch(0.7 0.1 150)");
    assert!(picker.color().fits_srgb());
    assert!(picker.set_channel(Channel::Chroma, 0.4));
    assert_eq!(picker.channel(Channel::Chroma), Some(0.4));
    assert!(!picker.color().fits_srgb());
    assert!(picker.value().fits_srgb());

    let settled = picker.settle().unwrap();
    assert!(settled.fits_srgb());
    assert_eq!((picker.color(), picker.value()), (settled, settled));
    let [lightness, chroma, hue] = settled.coords();
    assert_eq!((lightness, hue), (0.7, 150.0));
    assert!((0.1..0.25).contains(&chroma), "{chroma}");
}

/// With CSS Color 4's mapping, which vercel uses, a press near red or blue returns the thumb to
/// where it was.
#[test]
fn setting_the_space_it_has_leaves_a_gesture_alone() {
    let mut picker = picker(Space::Oklch, "oklch(0.7 0.1 150)");
    picker.set_channel(Channel::Chroma, 0.4);
    let live = picker.color();
    picker.set_space(Space::Oklch);
    assert_eq!(picker.color(), live);
    assert!(picker.settle().unwrap().fits_srgb());
}

#[test]
fn black_in_oklch_has_no_chroma_and_keeps_its_hue() {
    let mut picker = picker(Space::Oklch, "oklch(0.7 0.1 30)");
    picker.set_channel(Channel::Lightness, 0.0);
    let black = picker.settle().unwrap();
    assert_eq!(black.describe().to_string(), "black");
    assert_eq!(picker.channel(Channel::Chroma), Some(0.0));
    assert_eq!(picker.channel(Channel::Hue), Some(30.0));
}

#[test]
fn passing_the_hex_back_keeps_a_gesture_and_an_older_one_replaces_it() {
    let mut picker = picker(Space::Hsv, "transparent");
    let old = picker.value();
    picker.set_channel(Channel::Hue, 211.0);
    picker.set_channel(Channel::Saturation, 100.0);
    picker.set_value(color(&hex(&picker)));
    assert_eq!(picker.channel(Channel::Hue), Some(211.0));
    picker.set_channel(Channel::Alpha, 100.0);
    picker.set_value(old);
    assert_eq!(hex(&picker), "#00000000");
    assert_eq!(picker.settle(), None, "the app has it already");
}

#[test]
fn each_hue_step_at_the_edge_of_srgb_moves_the_hue_by_one() {
    for start in ["red", "blue", "lime", "oklch(0.5 0.4 0)"] {
        for step in [1.0, -1.0] {
            let mut picker = picker(Space::Oklch, start);
            for _ in 0..400 {
                let from = picker.channel(Channel::Hue).unwrap();
                let to = (from + step).rem_euclid(360.0);
                picker.set_channel(Channel::Hue, to);
                picker.settle();
                assert_eq!(
                    picker.channel(Channel::Hue),
                    Some(to),
                    "{start} from {from}"
                );
            }
        }
    }
}

#[test]
fn the_end_of_the_hue_strip_is_360_and_not_0() {
    for space in [Space::Hsv, Space::Hsl, Space::Oklch] {
        let mut picker = picker(space, "#3b82f6");
        picker.set_channel(Channel::Hue, 360.0);
        picker.settle();
        assert_eq!(picker.channel(Channel::Hue), Some(360.0), "{space:?}");
    }
}

#[test]
fn a_channel_lands_on_its_grid_and_within_its_range() {
    let mut picker = picker(Space::Srgb, "#102030");
    assert!(picker.set_channel(Channel::Red, 99.6));
    assert_eq!(picker.channel(Channel::Red), Some(100.0));
    assert!(picker.set_channel(Channel::Red, f64::INFINITY));
    assert!(picker.set_channel(Channel::Green, -5.0));
    assert!(picker.set_channel(Channel::Alpha, 40.0));
    assert_eq!(hex(&picker), "#ff003066");
    assert!(!picker.set_channel(Channel::Blue, f64::NAN));
    assert_eq!(hex(&picker), "#ff003066");
}

#[test]
fn a_color_from_outside_fits_srgb_and_the_channels_ranges() {
    for space in SPACES {
        for text in [
            "oklch(0.7 0.4 150)",
            "hsl(200 150% 100%)",
            "hsl(200 300% 40%)",
        ] {
            let mut picked = picker(space, "black");
            picked.pick(color(text));
            for picker in [picker(space, text), picked] {
                assert!(picker.color().fits_srgb(), "{text} in {space:?}");
                for channel in space.channels() {
                    let grid = channel.grid(space).unwrap();
                    let [min, max] = [grid.min(), grid.max()];
                    let value = picker.channel(channel).unwrap();
                    assert!(
                        (min..=max).contains(&value),
                        "{text} in {space:?}: {channel:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_saturation_past_the_range_moves_into_it() {
    // White, whatever the saturation, so it fits sRGB as it is.
    let mut picker = picker(Space::Hsl, "hsl(200 150% 100%)");
    picker.set_channel(Channel::Lightness, 50.0);
    assert_eq!(hex(&picker), color("hsl(200 100% 50%)").hex());
}

#[test]
fn a_new_space_keeps_the_color_and_reports_nothing() {
    let mut picker = picker(Space::Hsv, "#3b82f680");
    for space in [Space::Srgb, Space::Oklch, Space::Hsl, Space::Hsv] {
        picker.set_space(space);
        assert_eq!(
            (picker.color().space(), hex(&picker).as_str()),
            (space, "#3b82f680")
        );
        assert_eq!(picker.settle(), None);
    }
    picker.set_channel(Channel::Saturation, 0.0);
    picker.set_space(Space::Hsl);
    assert_eq!(picker.channel(Channel::Hue), Some(217.0));
    assert!(picker.settle().is_some());
}

#[test]
fn a_swatch_is_selected_by_its_looks_in_any_space() {
    let swatches = [
        color("red"),
        color("hsl(240 100% 50%)"),
        color("oklch(0.7 0.4 150)"),
        color("rgb(0 0 255 / 0.5)"),
    ];
    for space in SPACES {
        let mut picker = picker(space, "#0000ff");
        assert_eq!(picker.selected(&swatches), Some(1), "{space:?}");
        // One step of 255 off, which no one sees.
        picker.pick(color("#0000fe"));
        assert_eq!(picker.selected(&swatches), Some(1), "{space:?}");
        picker.pick(swatches[2]);
        picker.settle();
        assert_eq!(picker.selected(&swatches), Some(2), "{space:?}");
        picker.pick(swatches[3]);
        assert_eq!(picker.selected(&swatches), Some(3), "{space:?}");
        picker.pick(color("#0000f0"));
        assert_eq!(picker.selected(&swatches), None, "{space:?}");
    }
}

#[test]
fn after_any_inputs_and_a_settle_the_color_is_one_the_parts_can_show() {
    // A linear congruential generator, so a failure repeats.
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut random = || {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 33) as f64 / (1u64 << 31) as f64
    };
    let mut picker = picker(Space::Oklch, "#3b82f6");
    for _ in 0..20_000 {
        let any = |random: &mut dyn FnMut() -> f64| {
            let space = SPACES[(random() * 4.0) as usize];
            let scale = if space == Space::Srgb || space == Space::Oklch {
                1.5
            } else {
                400.0
            };
            let coords = [random(), random(), random()].map(|n| (n - 0.2) * scale);
            Color::new(space, coords, random() * 1.2).unwrap()
        };
        match (random() * 8.0) as usize {
            0 => {
                picker.pick(any(&mut random));
            }
            1 => picker.set_value(any(&mut random)),
            2 => picker.set_space(SPACES[(random() * 4.0) as usize]),
            _ => {
                let channel = CHANNELS[(random() * 9.0) as usize];
                picker.set_channel(channel, (random() - 0.2) * 400.0);
            }
        }
        assert!(picker.value().fits_srgb(), "{picker:?}");
        if random() < 0.5 {
            picker.settle();
            assert!(picker.color().fits_srgb(), "{picker:?}");
            assert_eq!(picker.value(), picker.color());
            assert_eq!(picker.settle(), None);
            let settled = picker;
            picker.set_value(color(&hex(&picker)));
            assert_eq!(picker, settled);
        }
    }
}
