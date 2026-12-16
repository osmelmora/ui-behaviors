use ui_behaviors::color::{Color, Description, HueName, Shade, Space, Strength, Tone};

fn color(text: &str) -> Color {
    Color::parse(text).unwrap_or_else(|| panic!("{text} isn't a color"))
}

fn made(space: Space, coords: [f64; 3]) -> Color {
    Color::new(space, coords, 1.0).unwrap()
}

fn assert_coords(color: Color, expected: [f64; 3], within: f64) {
    for (got, want) in color.coords().into_iter().zip(expected) {
        assert!((got - want).abs() <= within, "{color:?} isn't {expected:?}");
    }
}

const SPACES: [Space; 4] = [Space::Hsv, Space::Hsl, Space::Srgb, Space::Oklch];

#[test]
fn hex_reads_in_every_length() {
    assert_eq!(color("#f00"), made(Space::Srgb, [1.0, 0.0, 0.0]));
    assert_eq!(color("#F0F8").coords(), [1.0, 0.0, 1.0]);
    assert_eq!(color("#F0F8").rgba8(), [255, 0, 255, 0x88]);
    assert_eq!(color("#3b82f6").rgba8(), [59, 130, 246, 255]);
    assert_eq!(color(" #3B82F680\n").rgba8(), [59, 130, 246, 128]);
    for text in [
        "#",
        "#1",
        "#12",
        "#12345",
        "#1234567",
        "#123456789",
        "#12g",
        "#+12",
        "#é1",
    ] {
        assert_eq!(Color::parse(text), None, "{text}");
    }
}

#[test]
fn every_named_color_reads_in_any_case() {
    let mut count = 0;
    for entry in NAMED.split(", ") {
        let fields: Vec<&str> = entry.split(' ').collect();
        let byte = |at: usize| fields[at].parse::<u8>().unwrap();
        let expected = [byte(1), byte(2), byte(3), 255];
        assert_eq!(color(fields[0]).rgba8(), expected, "{entry}");
        assert_eq!(
            color(&fields[0].to_uppercase()).rgba8(),
            expected,
            "{entry}"
        );
        count += 1;
    }
    assert_eq!(count, 148);
    assert_eq!(color("transparent").rgba8(), [0, 0, 0, 0]);
    for text in [
        "currentcolor",
        "re",
        "red:",
        "red:ff0000",
        "redd",
        "ed",
        "red blue",
        ":",
    ] {
        assert_eq!(Color::parse(text), None, "{text}");
    }
}

#[test]
fn rgb_and_hsl_read_with_spaces_or_commas() {
    let half_red = Color::new(Space::Srgb, [1.0, 0.0, 0.0], 0.5).unwrap();
    assert_eq!(color("rgb(255 0 0 / 50%)"), half_red);
    assert_eq!(color("rgba(255, 0, 0, 0.5)"), half_red);
    assert_eq!(color("RGB( 255\n0  0/.5 )"), half_red);
    assert_eq!(color("rgb(100% 50% 0%)").coords(), [1.0, 0.5, 0.0]);
    assert_eq!(color("rgb(1e2 +5 0)").rgba8(), [100, 5, 0, 255]);
    assert_eq!(
        color("hsl(120deg 50% 25%)"),
        made(Space::Hsl, [120.0, 50.0, 25.0])
    );
    assert_eq!(
        color("hsl(120 50 25)"),
        made(Space::Hsl, [120.0, 50.0, 25.0])
    );
    assert_eq!(
        color("hsla(0.5turn, 50%, 25%, 1)").coords(),
        [180.0, 50.0, 25.0]
    );
    assert_eq!(color("hsl(100grad 50% 25%)").coords(), [90.0, 50.0, 25.0]);
    assert_eq!(color("hsl(-90 50% 25%)").coords(), [270.0, 50.0, 25.0]);
    assert_eq!(color("hsl(480 50% 25%)").coords(), [120.0, 50.0, 25.0]);
}

#[test]
fn oklab_and_oklch_read_in_oklch() {
    assert_eq!(
        color("oklch(70% 50% 150)"),
        made(Space::Oklch, [0.7, 0.2, 150.0])
    );
    assert_eq!(color("oklch(0.7 0.1 150 / 0.25)").alpha(), 0.25);
    assert_coords(color("oklch(0.7 0.1 2rad)"), [0.7, 0.1, 114.591_559], 1e-6);
    // 3, 4, 5: a chroma of 0.1 whose hue has a sine of 0.8.
    assert_coords(color("oklab(0.5 0.06 0.08)"), [0.5, 0.1, 53.130_102], 1e-6);
    assert_coords(color("oklab(50% 15% -20%)"), [0.5, 0.1, 306.869_898], 1e-6);
}

#[test]
fn none_reads_as_0_where_css_allows_it() {
    assert_eq!(color("oklch(0.7 0.1 none)").coords(), [0.7, 0.1, 0.0]);
    assert_eq!(color("rgb(none 255 0)").coords(), [0.0, 1.0, 0.0]);
    assert_eq!(color("rgb(255 0 0 / none)").alpha(), 0.0);
    assert_eq!(Color::parse("rgb(none, 0, 0)"), None);
}

#[test]
fn numbers_clamp_where_css_clamps_them() {
    assert_eq!(
        color("rgb(300 -20 0 / 2)"),
        made(Space::Srgb, [1.0, 0.0, 0.0])
    );
    assert_eq!(color("rgb(1e999 0 0)").coords(), [1.0, 0.0, 0.0]);
    assert_eq!(color("oklch(1.5 -0.1 0)").coords(), [1.0, 0.0, 0.0]);
    assert_eq!(color("hsl(0 -10% 50%)").coords(), [0.0, 0.0, 50.0]);
}

#[test]
fn other_text_is_no_color() {
    for text in [
        "",
        " ",
        "()",
        "rgb",
        "rgb()",
        "rgb(1 2)",
        "rgb(1 2 3 4)",
        "rgb(1, 2)",
        "rgb(1, 2, 3, 4, 5)",
        "rgb(1, 2, 3 / 4)",
        "rgb(1 2 3) x",
        "rgb(1 2 3",
        "rgb(1 2 3))",
        "rgb (1 2 3)",
        "rgb(1deg 2 3)",
        "rgb(inf 0 0)",
        "rgb(nan 0 0)",
        "rgb(1_0 0 0)",
        "rgb(1e 0 0)",
        "rgb(. 0 0)",
        "rgb(1 2 é)",
        "hsl(10% 50% 50%)",
        "hsl(1e999 50% 50%)",
        "hsl(0 50% 1e999%)",
        "oklab(0.5, 0.1, 0.1)",
        "oklab(0.5 1e999 0)",
        "oklch(0.5, 0.1, 10)",
        "oklch(0.5 0.1 1 / 1 / 1)",
        "lab(50 0 0)",
        "lch(50 0 0)",
        "hwb(0 0% 0%)",
        "color(srgb 1 0 0)",
        "url(red)",
    ] {
        assert_eq!(Color::parse(text), None, "{text:?}");
    }
}

#[test]
fn long_text_reads_in_linear_time() {
    let digits = "1".repeat(200_000);
    let texts = [
        format!("rgb({digits}x 0 0)"),
        format!("rgb({} 0)", "1 ".repeat(100_000)),
        format!("rgb({})", ",".repeat(200_000)),
        format!("rgb({})", "/".repeat(200_000)),
        "(".repeat(200_000),
        "#".repeat(200_000),
        "a".repeat(200_000),
        " ".repeat(200_000),
    ];
    let start = std::time::Instant::now();
    for text in &texts {
        assert_eq!(Color::parse(text), None);
    }
    // A quadratic reader takes tens of seconds here.
    assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
}

#[test]
fn a_color_holds_finite_numbers_a_hue_on_the_wheel_and_an_opacity_from_0_to_1() {
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for space in SPACES {
            assert_eq!(Color::new(space, [bad, 0.0, 0.0], 1.0), None);
            assert_eq!(Color::new(space, [0.0, bad, 0.0], 1.0), None);
            assert_eq!(Color::new(space, [0.0, 0.0, bad], 1.0), None);
            assert_eq!(Color::new(space, [0.0, 0.0, 0.0], bad), None);
        }
    }
    let hue = |degrees| made(Space::Hsv, [degrees, 50.0, 50.0]).coords()[0];
    assert_eq!(
        [hue(-30.0), hue(0.0), hue(360.0), hue(370.0)],
        [330.0, 0.0, 360.0, 10.0]
    );
    assert_eq!(made(Space::Oklch, [0.5, 0.1, 400.0]).coords()[2], 40.0);
    assert_eq!(
        made(Space::Oklch, [0.5, -0.1, 330.0]).coords(),
        [0.5, 0.0, 330.0],
        "a chroma under 0 is none, as in CSS"
    );
    assert_eq!(
        made(Space::Srgb, [1.2, -0.5, 400.0]).coords(),
        [1.2, -0.5, 400.0]
    );
    let alpha = |alpha| Color::new(Space::Srgb, [0.0; 3], alpha).unwrap().alpha();
    assert_eq!([alpha(-1.0), alpha(0.5), alpha(2.0)], [0.0, 0.5, 1.0]);
}

#[test]
fn no_conversion_of_an_extreme_color_overflows() {
    let extremes = [
        f64::MIN,
        -1e6,
        -1.0,
        -f64::MIN_POSITIVE,
        0.0,
        1.0,
        100.0,
        1e6,
        f64::MAX,
    ];
    for space in SPACES {
        for a in extremes {
            for b in extremes {
                for c in extremes {
                    let start = made(space, [a, b, c]);
                    for to in SPACES {
                        let end = start.to(to);
                        let fitted = start.fit_srgb().to(to);
                        for n in end.coords().into_iter().chain(fitted.coords()) {
                            assert!(n.is_finite(), "{start:?} to {to:?}: {end:?}, {fitted:?}");
                        }
                    }
                    assert!(start.fit_srgb().fits_srgb(), "{start:?}");
                }
            }
        }
    }
}

/// CSS Color 4's published values for sRGB red, and the CSS Working Group's sample code's for
/// `#7654cd`.
#[test]
fn conversions_match_css_color_4() {
    let red = color("red");
    assert_coords(red.to(Space::Oklch), [0.62796, 0.25768, 29.2339], 1e-4);
    assert_coords(red.to(Space::Hsl), [0.0, 100.0, 50.0], 1e-9);
    assert_coords(red.to(Space::Hsv), [0.0, 100.0, 100.0], 1e-9);
    let purple = color("#7654cd");
    assert_coords(purple.to(Space::Hsl), [256.8595, 54.7511, 56.6667], 1e-4);
    assert_coords(purple.to(Space::Hsv), [256.8595, 59.0244, 80.3922], 1e-4);
    assert_coords(color("white").to(Space::Oklch), [1.0, 0.0, 0.0], 1e-5);
    assert_coords(color("black").to(Space::Oklch), [0.0, 0.0, 0.0], 1e-9);
}

#[test]
fn every_color_of_a_coarse_grid_comes_back_from_every_space() {
    let steps = || (0..=255u16).step_by(15);
    for (red, green, blue) in steps()
        .flat_map(|r| steps().map(move |g| (r, g)))
        .flat_map(|(r, g)| steps().map(move |b| (r, g, b)))
    {
        let bytes = [red, green, blue].map(|n| n as u8);
        let start = made(Space::Srgb, bytes.map(|n| f64::from(n) / 255.0));
        let mut round = start;
        for space in SPACES {
            assert_eq!(
                start.to(space).rgba8()[..3],
                bytes,
                "{start:?} in {space:?}"
            );
            assert!(start.to(space).fits_srgb(), "{start:?} in {space:?}");
            round = round.to(space);
            // CSS text rounds OKLCH's numbers by up to one step of 255.
            let css = start.to(space).css();
            let off = if space == Space::Oklch { 1 } else { 0 };
            for (read, byte) in color(&css).rgba8().into_iter().zip(bytes) {
                assert!(read.abs_diff(byte) <= off, "{start:?} as {css}");
            }
        }
        assert_coords(round.to(Space::Srgb), start.coords(), 1e-8);
        assert_eq!(color(&start.hex()).rgba8(), start.rgba8());
    }
}

#[test]
fn a_gray_keeps_its_hue_between_hsv_and_hsl_and_gets_0_from_the_others() {
    let gray = made(Space::Hsv, [210.0, 0.0, 50.0]);
    assert_coords(gray.to(Space::Hsl), [210.0, 0.0, 50.0], 1e-9);
    assert_coords(gray.to(Space::Hsl).to(Space::Hsv), [210.0, 0.0, 50.0], 1e-9);
    assert_coords(
        made(Space::Hsv, [210.0, 80.0, 0.0]).to(Space::Hsl),
        [210.0, 0.0, 0.0],
        1e-9,
    );
    assert_coords(color("gray").to(Space::Hsl), [0.0, 0.0, 50.196], 1e-3);
    assert_eq!(gray.to(Space::Oklch).coords()[2], 0.0);
}

#[test]
fn a_color_outside_srgb_keeps_its_coordinates_through_hsl_and_hsv() {
    let light = made(Space::Srgb, [1.2, 1.1, 1.0]);
    for space in SPACES {
        assert_coords(light.to(space).to(Space::Srgb), light.coords(), 1e-6);
    }
}

#[test]
fn css_writes_each_space_in_its_syntax() {
    let red = color("red");
    assert_eq!(red.hex(), "#ff0000");
    assert_eq!(red.css(), "rgb(255 0 0)");
    assert_eq!(red.to(Space::Hsl).css(), "hsl(0 100% 50%)");
    assert_eq!(red.to(Space::Hsv).css(), "hsl(0 100% 50%)");
    assert_eq!(red.to(Space::Oklch).css(), "oklch(0.628 0.2577 29.23)");
    assert_eq!(color("white").to(Space::Oklch).css(), "oklch(1 0 0)");
    assert_eq!(
        made(Space::Srgb, [0.833, 0.0, 0.2076]).css(),
        "rgb(212.41 0 52.94)"
    );
    let half = Color::new(Space::Srgb, [0.0; 3], 0.5).unwrap();
    assert_eq!(
        (half.css(), half.hex()),
        ("rgb(0 0 0 / 0.5)".into(), "#00000080".into())
    );
}

#[test]
fn srgb_syntaxes_clip_a_wider_color() {
    let wide = made(Space::Srgb, [1.2, -0.1, 0.5]);
    assert_eq!(wide.css(), "rgb(255 0 127.5)");
    assert_eq!(wide.hex(), "#ff0080");
    assert_eq!(
        made(Space::Hsl, [10.0, 120.0, 50.0]).css(),
        "hsl(10 100% 50%)"
    );
}

#[test]
fn fitting_srgb_lowers_the_chroma_alone_and_no_more_than_it_must() {
    for hue in (0..360).step_by(5).map(f64::from) {
        for lightness in [0.05, 0.3, 0.5, 0.7, 0.95] {
            let wide = made(Space::Oklch, [lightness, 0.4, hue]);
            assert!(!wide.fits_srgb(), "{wide:?}");
            let fitted = wide.fit_srgb();
            assert_eq!(fitted.space(), Space::Oklch);
            assert!(fitted.fits_srgb(), "{fitted:?}");
            let [l, chroma, h] = fitted.coords();
            assert_eq!((l, h), (lightness, hue));
            let more = made(Space::Oklch, [lightness, chroma + 1e-5, hue]);
            assert!(!more.fits_srgb(), "{wide:?} to {fitted:?}");
            assert_eq!(fitted.fit_srgb(), fitted);
        }
    }
    let clipped = made(Space::Hsl, [120.0, 150.0, 50.0]).fit_srgb();
    assert_eq!(clipped.space(), Space::Hsl);
    assert!(clipped.fits_srgb());
}

#[test]
fn fitting_leaves_a_color_that_fits_as_it_is() {
    for text in [
        "red",
        "white",
        "black",
        "hsl(210 50% 100%)",
        "oklch(0.7 0.1 150)",
    ] {
        assert_eq!(color(text).fit_srgb(), color(text));
    }
}

#[test]
fn a_color_past_white_or_black_fits_as_white_or_black_with_its_hue() {
    for (lightness, end, name) in [
        (1.2, 1.0, Shade::White),
        (1.0, 1.0, Shade::White),
        (0.0, 0.0, Shade::Black),
        (-0.2, 0.0, Shade::Black),
    ] {
        // The smaller chroma is inside sRGB's edge already.
        for chroma in [0.2, 0.000_1] {
            let color = Color::new(Space::Oklch, [lightness, chroma, 30.0], 0.5).unwrap();
            let fitted = color.fit_srgb();
            assert_eq!(fitted.coords(), [end, 0.0, 30.0], "{color:?}");
            assert_eq!(
                fitted.describe(),
                Description::Translucent {
                    shade: name,
                    percent: 50
                }
            );
        }
    }
}

#[test]
fn distance_is_measured_in_oklab() {
    let red = color("red");
    assert_eq!(red.distance(red), 0.0);
    assert!(red.distance(color("#fe0000")) < 0.02);
    assert!((color("black").distance(color("white")) - 1.0).abs() < 1e-5);
    assert_eq!(red.distance(color("rgb(255 0 0 / 0)")), 0.0);
    assert!(red.distance(color("red").to(Space::Hsl)) < 1e-12);
}

#[test]
fn a_color_is_described_in_words() {
    for (text, words) in [
        ("rgb(0 0 255)", "vivid blue"),
        ("red", "vivid red"),
        ("navy", "dark blue"),
        ("#00008b", "dark blue"),
        ("black", "black"),
        ("white", "white"),
        ("gray", "gray"),
        ("#333", "dark gray"),
        ("#ddd", "light gray"),
        ("oklch(0.4 0.25 265)", "dark vivid blue"),
        ("oklch(0.9 0.05 100)", "light grayish yellow"),
        ("oklch(0.6 0.1 355)", "pink"),
        ("oklch(0.6 0.1 360)", "pink"),
        ("transparent", "transparent"),
        ("rgb(0 0 255 / 0.5)", "vivid blue, 50% opaque"),
        ("rgb(0 0 0 / 25%)", "black, 25% opaque"),
    ] {
        assert_eq!(color(text).describe().to_string(), words, "{text}");
    }
}

#[test]
fn each_hue_name_starts_where_the_one_before_ends() {
    let name = |hue: f64| match made(Space::Oklch, [0.6, 0.1, hue]).describe() {
        Description::Opaque(Shade::Hue {
            tone: Tone::Plain,
            strength: Strength::Plain,
            name,
        }) => name,
        other => panic!("{other:?}"),
    };
    for (start, before, after) in [
        (20.0, HueName::Pink, HueName::Red),
        (45.0, HueName::Red, HueName::Orange),
        (70.0, HueName::Orange, HueName::Yellow),
        (110.0, HueName::Yellow, HueName::Lime),
        (135.0, HueName::Lime, HueName::Green),
        (170.0, HueName::Green, HueName::Cyan),
        (215.0, HueName::Cyan, HueName::Blue),
        (270.0, HueName::Blue, HueName::Purple),
        (320.0, HueName::Purple, HueName::Magenta),
        (350.0, HueName::Magenta, HueName::Pink),
    ] {
        assert_eq!(
            (name(start - 0.01), name(start)),
            (before, after),
            "{start}"
        );
    }
}

/// The 148 names and their bytes, from the npm package `color-name`.
const NAMED: &str = "aliceblue 240 248 255, antiquewhite 250 235 215, aqua 0 255 255, aquamarine 127 255 212, \
    azure 240 255 255, beige 245 245 220, bisque 255 228 196, black 0 0 0, blanchedalmond 255 \
    235 205, blue 0 0 255, blueviolet 138 43 226, brown 165 42 42, burlywood 222 184 135, \
    cadetblue 95 158 160, chartreuse 127 255 0, chocolate 210 105 30, coral 255 127 80, \
    cornflowerblue 100 149 237, cornsilk 255 248 220, crimson 220 20 60, cyan 0 255 255, \
    darkblue 0 0 139, darkcyan 0 139 139, darkgoldenrod 184 134 11, darkgray 169 169 169, \
    darkgreen 0 100 0, darkgrey 169 169 169, darkkhaki 189 183 107, darkmagenta 139 0 139, \
    darkolivegreen 85 107 47, darkorange 255 140 0, darkorchid 153 50 204, darkred 139 0 0, \
    darksalmon 233 150 122, darkseagreen 143 188 143, darkslateblue 72 61 139, darkslategray 47 \
    79 79, darkslategrey 47 79 79, darkturquoise 0 206 209, darkviolet 148 0 211, deeppink 255 \
    20 147, deepskyblue 0 191 255, dimgray 105 105 105, dimgrey 105 105 105, dodgerblue 30 144 \
    255, firebrick 178 34 34, floralwhite 255 250 240, forestgreen 34 139 34, fuchsia 255 0 255, \
    gainsboro 220 220 220, ghostwhite 248 248 255, gold 255 215 0, goldenrod 218 165 32, gray \
    128 128 128, green 0 128 0, greenyellow 173 255 47, grey 128 128 128, honeydew 240 255 240, \
    hotpink 255 105 180, indianred 205 92 92, indigo 75 0 130, ivory 255 255 240, khaki 240 230 \
    140, lavender 230 230 250, lavenderblush 255 240 245, lawngreen 124 252 0, lemonchiffon 255 \
    250 205, lightblue 173 216 230, lightcoral 240 128 128, lightcyan 224 255 255, \
    lightgoldenrodyellow 250 250 210, lightgray 211 211 211, lightgreen 144 238 144, lightgrey \
    211 211 211, lightpink 255 182 193, lightsalmon 255 160 122, lightseagreen 32 178 170, \
    lightskyblue 135 206 250, lightslategray 119 136 153, lightslategrey 119 136 153, \
    lightsteelblue 176 196 222, lightyellow 255 255 224, lime 0 255 0, limegreen 50 205 50, \
    linen 250 240 230, magenta 255 0 255, maroon 128 0 0, mediumaquamarine 102 205 170, \
    mediumblue 0 0 205, mediumorchid 186 85 211, mediumpurple 147 112 219, mediumseagreen 60 179 \
    113, mediumslateblue 123 104 238, mediumspringgreen 0 250 154, mediumturquoise 72 209 204, \
    mediumvioletred 199 21 133, midnightblue 25 25 112, mintcream 245 255 250, mistyrose 255 228 \
    225, moccasin 255 228 181, navajowhite 255 222 173, navy 0 0 128, oldlace 253 245 230, olive \
    128 128 0, olivedrab 107 142 35, orange 255 165 0, orangered 255 69 0, orchid 218 112 214, \
    palegoldenrod 238 232 170, palegreen 152 251 152, paleturquoise 175 238 238, palevioletred \
    219 112 147, papayawhip 255 239 213, peachpuff 255 218 185, peru 205 133 63, pink 255 192 \
    203, plum 221 160 221, powderblue 176 224 230, purple 128 0 128, rebeccapurple 102 51 153, \
    red 255 0 0, rosybrown 188 143 143, royalblue 65 105 225, saddlebrown 139 69 19, salmon 250 \
    128 114, sandybrown 244 164 96, seagreen 46 139 87, seashell 255 245 238, sienna 160 82 45, \
    silver 192 192 192, skyblue 135 206 235, slateblue 106 90 205, slategray 112 128 144, \
    slategrey 112 128 144, snow 255 250 250, springgreen 0 255 127, steelblue 70 130 180, tan \
    210 180 140, teal 0 128 128, thistle 216 191 216, tomato 255 99 71, turquoise 64 224 208, \
    violet 238 130 238, wheat 245 222 179, white 255 255 255, whitesmoke 245 245 245, yellow 255 \
    255 0, yellowgreen 154 205 50";
