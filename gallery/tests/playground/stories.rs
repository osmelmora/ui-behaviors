//! Every story's every variant, headless: on the Playground's stage with its R replay, and in the
//! reader's reports, whose pattern verdicts must be the ones known for this Rune revision.

use std::time::Duration;

use gallery::reader::{self, Verdict};
use gallery::script::{self, Press, Step};
use gallery::staged;
use gallery::story::{Def, Entry, Slot, Variant};
use rune::rune_a11y::Live;
use rune::{App, Cx, El, Env, Key, KeyEvent, Mods, col, el};
use rune_ui_behaviors::testing::{MissingSemantics, PatternError, PatternReport};

use MissingSemantics::*;

/// What each variant's pattern verdict must be.
#[derive(Debug, PartialEq)]
enum Expect {
    /// Every check passes and nothing is missing.
    Pass,
    /// Every check passes; these kinds of property are missing, each once, in the order the
    /// checker first meets them.
    Missing(&'static [MissingSemantics]),
    /// This behavior has no WAI-ARIA APG pattern to check; its replay still runs.
    NoPattern,
}

use Expect::*;

const VERDICTS: &[(&str, &str, Expect)] = &[
    ("Navigation/Tabs", "Automatic", Pass),
    ("Navigation/Tabs", "Manual", Pass),
    ("Navigation/Tabs", "Right to left", Pass),
    ("Navigation/Tabs", "Vertical", Pass),
    ("Navigation/Toolbar", "Formatting", Pass),
    ("Navigation/Toolbar", "Right to left", Pass),
    ("Navigation/Toolbar", "Vertical", Pass),
    ("Navigation/Spatial focus", "Board", Pass),
    ("Navigation/Spatial focus", "Disabled skipped", Pass),
    ("Navigation/Navigation menu", "Site", Pass),
    ("Navigation/Navigation menu", "Vertical", Pass),
    ("Navigation/Pagination", "Results", Pass),
    ("Inputs/Slider", "Volume", Pass),
    ("Inputs/Slider", "Price range", Pass),
    ("Inputs/Slider", "Right to left", Pass),
    ("Inputs/Slider", "Inside the track", Pass),
    ("Inputs/Number input", "Quantity", Pass),
    ("Inputs/Number input", "Amount", Pass),
    ("Inputs/Number input", "German amount", Pass),
    ("Inputs/OTP input", "Digits", Pass),
    ("Inputs/OTP input", "Alphanumeric", Pass),
    ("Inputs/OTP input", "Right to left", Pass),
    ("Inputs/Password input", "Sign in", Pass),
    ("Inputs/Password input", "New password", Pass),
    ("Inputs/Date input", "Month first", Pass),
    ("Inputs/Date input", "Day first with bounds", Pass),
    ("Inputs/Date input", "Right to left", Pass),
    ("Inputs/Date and time input", "With seconds", Pass),
    ("Inputs/Time input", "12-hour", Pass),
    ("Inputs/Time input", "24-hour", Pass),
    ("Inputs/Time input", "Korean", Pass),
    ("Inputs/Time input", "Disabled", Pass),
    ("Inputs/Time input", "Read-only", Pass),
    ("Inputs/Field", "Shipping", Pass),
    ("Inputs/Field", "Server error", Pass),
    ("Inputs/Inline edit", "Crew", Pass),
    ("Inputs/Combobox", "Strict", Pass),
    ("Inputs/Combobox", "Inline completion", Pass),
    ("Inputs/Combobox", "Grouped", Pass),
    ("Inputs/Combobox", "Fuzzy", Pass),
    ("Inputs/Combobox", "Multiple", Pass),
    ("Inputs/Autocomplete", "Search", Pass),
    ("Inputs/Autocomplete", "Inline completion", Pass),
    ("Inputs/Async combobox", "Search", Pass),
    ("Inputs/Async combobox", "Without messages", Pass),
    ("Inputs/Command", "Inline and palette", Pass),
    ("Inputs/Command", "Right to left", Pass),
    ("Inputs/Trigger menu", "Message", Pass),
    ("Inputs/Trigger menu", "Commands", Pass),
    ("Inputs/Trigger menu", "Task", Pass),
    ("Inputs/Trigger menu", "Tokens", Pass),
    ("Inputs/Select", "Coffee", Pass),
    ("Inputs/Select", "Sold out value", Pass),
    ("Inputs/Select", "Grouped", Pass),
    ("Inputs/Select", "Multiple", Pass),
    ("Inputs/Radio group", "Delivery", Pass),
    ("Inputs/Radio group", "Right to left", Pass),
    ("Inputs/Segmented control", "Horizontal", Pass),
    ("Inputs/Segmented control", "Vertical", Pass),
    ("Pickers/Calendar", "Single", Pass),
    ("Pickers/Calendar", "Range across two months", Pass),
    ("Pickers/Calendar", "Right to left", Pass),
    ("Pickers/Calendar", "Bookings", Pass),
    ("Pickers/DatePicker", "Single", Pass),
    ("Pickers/DatePicker", "Range", Pass),
    ("Pickers/DatePicker", "Day-first", Pass),
    ("Pickers/DatePicker", "Booked out", Pass),
    ("Pickers/Color picker", "Area and opacity", Pass),
    ("Pickers/Color picker", "Red, green and blue", Pass),
    ("Lists/Native listbox", "Single", Pass),
    ("Lists/Native listbox", "Banana selected", Pass),
    ("Lists/Native listbox", "Grouped", Pass),
    ("Lists/Virtual listbox", "Single", Pass),
    ("Lists/Virtual listbox", "Multiple", Pass),
    ("Lists/Virtual listbox", "Grouped", Pass),
    ("Lists/Tree", "Single", Pass),
    ("Lists/Tree", "Multiple", Pass),
    ("Lists/Tree", "Right to left", Pass),
    ("Lists/Tree", "Checkboxes", Pass),
    ("Lists/Tree", "Ten thousand rows", Pass),
    ("Lists/Waterfall", "Page load", Pass),
    ("Lists/Waterfall", "Right to left", Pass),
    ("Lists/Data grid", "Sheet", Pass),
    ("Lists/Data grid", "Seats", Pass),
    ("Lists/Data grid", "Right to left", Pass),
    ("Lists/Reorder", "Playlist", Pass),
    ("Lists/Reorder", "Right to left", Pass),
    ("Lists/Reorder", "Long list", Pass),
    ("Lists/Tree reorder", "Pages", Pass),
    ("Lists/Tree reorder", "Right to left", Pass),
    ("Lists/Stick to bottom", "Build log", Pass),
    ("Lists/Stick to bottom", "Wide threshold", Pass),
    ("Lists/Transfer", "Board", Pass),
    ("Lists/Transfer", "Right to left", Pass),
    ("Lists/Transfer", "Several at once", Pass),
    ("Menus/Menu button", "Left to right", Pass),
    ("Menus/Menu button", "Right to left", Pass),
    ("Menus/Context menu", "Over an area", Pass),
    ("Menus/Menubar", "Editor", Pass),
    ("Menus/Menubar", "Right to left", Pass),
    ("Menus/Menubar", "Vertical", Pass),
    ("Overlays/Dialog", "Dialog", Pass),
    ("Overlays/Dialog", "Alert dialog", Pass),
    ("Overlays/Dialog", "Select inside", Pass),
    ("Overlays/Drawer", "Move goal", Pass),
    ("Overlays/Popover", "Flow", Pass),
    (
        "Overlays/Tooltip",
        "Two triggers",
        Missing(&[TooltipReadOnce]),
    ),
    ("Overlays/Hover card", "Profiles", Pass),
    ("Overlays/Toast", "Stack", Pass),
    ("Layout/Splitter", "Editor", Pass),
    ("Layout/Splitter", "Right to left", Pass),
    ("Layout/Splitter", "Stacked", Pass),
    ("Layout/Carousel", "One to a page", Pass),
    ("Layout/Carousel", "Three to a page", Pass),
    ("Layout/Carousel", "Vertical", Pass),
    ("Layout/Carousel", "Rotating", Pass),
    ("Direct manipulation/Move", "Stickers", Pass),
    ("Direct manipulation/Move", "Notes on a grid", Pass),
    ("Direct manipulation/Resize", "Frames", Pass),
    ("Direct manipulation/Resize", "Windows", Pass),
    ("Direct manipulation/Resize", "Move handles", Pass),
    ("Direct manipulation/Image cropper", "Free", NoPattern),
    (
        "Direct manipulation/Image cropper",
        "16:9 with a least size",
        NoPattern,
    ),
    ("Direct manipulation/Area", "XY pad", Pass),
    ("Direct manipulation/Area", "Color", Pass),
    ("Direct manipulation/Lasso", "Shapes", Pass),
    ("Direct manipulation/Lasso", "Photos", Pass),
    ("Direct manipulation/Connect", "Schema", Pass),
    ("Direct manipulation/Spans", "Day", Pass),
    ("Direct manipulation/Spans", "Week", Pass),
    ("Direct manipulation/Viewport", "Whiteboard", Pass),
    ("Disclosure/Accordion", "Single", Pass),
    ("Disclosure/Accordion", "Multiple", Pass),
    ("Disclosure/Accordion", "One always open", Pass),
    ("Disclosure/Collapsible", "Order details", Pass),
];

/// The kinds of missing property, each once, in the order first met.
fn kinds(report: &PatternReport) -> Vec<MissingSemantics> {
    let mut kinds = Vec::new();
    for u in &report.unsupported {
        if !kinds.contains(&u.semantics) {
            kinds.push(u.semantics);
        }
    }
    kinds
}

const FRAME: f64 = 1.0 / 60.0;

#[test]
fn every_variant_replays_on_the_stage_and_keeps_its_widget() {
    for entry in gallery::stories::all() {
        for (i, name) in entry.variant_names().into_iter().enumerate() {
            let mut rt = App::new(gallery::spec())
                .playground(gallery::playground())
                .headless_runtime((1240.0, 780.0), Env::new(false, 1.0));
            rt.frame(0.0);
            rt.open_playground(entry.path(), Some(name));
            rt.playground_trigger('r');
            let frames = ((script::end(entry.script(i)) + 1.0) / FRAME).ceil() as usize;
            for _ in 0..frames {
                rt.frame(FRAME);
            }
            assert!(
                rt.playground_element(entry.widget()).is_some(),
                "{} / {name}: the stage lost {}",
                entry.path(),
                entry.widget()
            );
        }
    }
}

fn assert_verdict(what: &str, verdict: &Verdict, expected: &Expect) {
    match (verdict, expected) {
        (Verdict::Checked(Ok(_)), Pass) => {}
        (Verdict::Checked(Err(PatternError::UnsupportedSemantics(r))), Missing(kinds_expected)) => {
            assert_eq!(kinds(r), kinds_expected.to_vec(), "{what}")
        }
        (Verdict::NoPattern, NoPattern) => {}
        (other, expected) => panic!("{what}: {other:?}, expected {expected:?}"),
    }
}

#[test]
fn every_variant_has_its_known_verdict_and_a_whole_transcript() {
    reader::start();
    let mut seen = Vec::new();
    for entry in gallery::stories::all() {
        for (i, name) in entry.variant_names().into_iter().enumerate() {
            let what = format!("{} / {name}", entry.path());
            let report = reader::wait(entry.path(), i, Duration::from_secs(900))
                .unwrap_or_else(|| panic!("{what}: no report"));
            let expected = &VERDICTS
                .iter()
                .find(|(path, variant, _)| *path == entry.path() && *variant == name)
                .unwrap_or_else(|| panic!("{what}: no expected verdict"))
                .2;
            assert_verdict(&what, &report.verdict, expected);
            assert_eq!(report.replay_stopped, None, "{what}");
            assert_eq!(
                report.lines.len(),
                entry.script(i).len() + 1,
                "{what}: a line for the start and each step"
            );
            assert!(
                report.lines.iter().all(|l| l.heard.is_some()),
                "{what}: focus is somewhere after every step: {:#?}",
                report.lines
            );
            seen.push((entry.path(), name));
        }
    }
    let unknown: Vec<_> = VERDICTS
        .iter()
        .filter(|(p, v, _)| !seen.contains(&(*p, *v)))
        .collect();
    assert!(
        unknown.is_empty(),
        "verdicts for variants the gallery doesn't have: {unknown:?}"
    );
}

#[derive(Default)]
struct NoPatternStory {
    slot: Slot,
}

staged!(NoPatternStory);

fn no_pattern_view(_: &NoPatternStory, _: &mut Cx<NoPatternStory>) -> El {
    col()
        .child(
            el().key("first")
                .role("button")
                .label("First")
                .focusable(true)
                .size(80.0, 24.0),
        )
        .child(
            el().key("second")
                .role("button")
                .label("Second")
                .focusable(true)
                .size(80.0, 24.0),
        )
}

const NO_PATTERN_SCRIPT: &[Step] = &[Step::key(Press::Tab, "Tab to second button")];

static NO_PATTERN_DEF: Def<NoPatternStory> = Def {
    path: "Test/No pattern",
    init: NoPatternStory::default,
    view: no_pattern_view,
    poll: None,
    size: (320.0, 160.0),
    widget: "first",
    variants: &[Variant {
        name: "Plain",
        apply: |_| {},
        start: "first",
        script: NO_PATTERN_SCRIPT,
        pattern: None,
    }],
};

#[test]
fn variant_without_pattern_reports_no_pattern_and_still_replays() {
    let report = NO_PATTERN_DEF.report(0);
    assert_verdict("Test/No pattern / Plain", &report.verdict, &NoPattern);
    assert_eq!(report.replay_stopped, None);
    assert_eq!(report.lines.len(), NO_PATTERN_SCRIPT.len() + 1);
    assert_eq!(
        report.lines[0]
            .heard
            .as_ref()
            .and_then(|h| h.key.as_deref()),
        Some("first")
    );
    assert_eq!(
        report.lines[1]
            .heard
            .as_ref()
            .and_then(|h| h.key.as_deref()),
        Some("second")
    );
}

#[test]
fn each_splitter_handle_is_named_after_the_pane_before_it() {
    let entry = gallery::stories::all()
        .into_iter()
        .find(|entry| entry.path() == "Layout/Splitter")
        .expect("the splitter story");
    let side_by_side = [
        ("split/handle/0", "Resize files"),
        ("split/handle/1", "Resize editor"),
    ];
    let names: [(&str, &[(&str, &str)]); 3] = [
        ("Editor", &side_by_side),
        ("Right to left", &side_by_side),
        ("Stacked", &[("split/handle/0", "Resize inbox")]),
    ];
    for (i, variant) in entry.variant_names().into_iter().enumerate() {
        let expected = names
            .iter()
            .find(|(name, _)| *name == variant)
            .unwrap_or_else(|| panic!("{variant}: no expected names"))
            .1;
        let report = entry.report(i);
        let mut heard: Vec<(String, String)> = report
            .lines
            .iter()
            .filter_map(|line| line.heard.as_ref())
            .filter_map(|h| Some((h.key.clone()?, h.name.clone()?)))
            .filter(|(key, _)| key.starts_with("split/handle/"))
            .collect();
        heard.sort();
        heard.dedup();
        let expected: Vec<(String, String)> = expected
            .iter()
            .map(|&(key, name)| (key.to_owned(), name.to_owned()))
            .collect();
        assert_eq!(heard, expected, "{variant}");
    }
}

#[test]
fn a_nudge_on_the_move_board_is_heard_once_and_assertively() {
    let mut rt = App::new(gallery::spec())
        .playground(gallery::playground())
        .headless_runtime((1240.0, 780.0), Env::new(false, 1.0));
    rt.frame(0.0);
    rt.open_playground("Direct manipulation/Move", Some("Stickers"));
    for _ in 0..3 {
        rt.frame(FRAME);
    }
    rt.update(|_, tx| tx.focus("board/row/Cactus", true));
    rt.frame(FRAME);
    let live = |rt: &rune::Runtime<gallery::Root>| -> Vec<(Live, String)> {
        (rt.accessibility_tree().nodes.into_iter())
            .filter_map(|(_, node)| {
                let live = node.live().filter(|&live| live != Live::Off)?;
                Some((live, node.label()?.trim_end_matches('\u{200B}').to_owned()))
            })
            .collect()
    };
    let before = live(&rt);
    let alt = Mods {
        alt: true,
        ..Mods::default()
    };
    rt.key(KeyEvent {
        key: Key::Right,
        mods: alt,
    });
    for _ in 0..3 {
        rt.frame(FRAME);
    }
    let changed: Vec<_> = (live(&rt).into_iter())
        .filter(|node| !before.contains(node))
        .collect();
    assert_eq!(
        changed,
        [(Live::Assertive, "Cactus moved to 28, 28.".to_owned())]
    );
}

#[test]
fn the_lasso_s_swap_is_a_tab_stop_after_the_items_that_space_and_enter_press() {
    let lasts = [
        ("Shapes", "canvas/row/Tile", "canvas/row/Circle"),
        ("Photos", "canvas/row/Harbor", "canvas/row/Beach"),
    ];
    for (variant, last, first) in lasts {
        let mut rt = App::new(gallery::spec())
            .playground(gallery::playground())
            .headless_runtime((1240.0, 780.0), Env::new(false, 1.0));
        rt.frame(0.0);
        rt.open_playground("Direct manipulation/Lasso", Some(variant));
        for _ in 0..3 {
            rt.frame(FRAME);
        }
        rt.update(move |_, tx| tx.focus(last, true));
        rt.frame(FRAME);
        let press = |rt: &mut rune::Runtime<gallery::Root>, key: Key| {
            rt.key(KeyEvent {
                key,
                mods: Mods::default(),
            });
            for _ in 0..2 {
                rt.frame(FRAME);
            }
        };
        let focused = |rt: &rune::Runtime<gallery::Root>| {
            (rt.elements().into_iter())
                .find(|e| e.focused)
                .and_then(|e| e.key)
        };
        let place = |rt: &rune::Runtime<gallery::Root>| rt.playground_element(first).unwrap().rect;
        assert_eq!(focused(&rt).as_deref(), Some(last), "{variant}");
        press(&mut rt, Key::Tab);
        assert_eq!(focused(&rt).as_deref(), Some("swap"), "{variant}");
        let start = place(&rt);
        press(&mut rt, Key::Text(" ".into()));
        let swapped = place(&rt);
        assert_ne!(swapped, start, "{variant}: Space swaps");
        press(&mut rt, Key::Enter);
        assert_eq!(place(&rt), start, "{variant}: Enter swaps back");
    }
}

#[test]
fn a_waterfall_s_bars_line_up_with_its_axis_and_a_selected_row_shows_its_times() {
    // The page loads from 0 to 1040 ms, on an axis 360 points wide.
    let points = |milliseconds: f32| milliseconds / 1040.0 * 360.0;
    // `Enter` is on user.json in the first script, and on app.js in the second.
    let shown = [
        (
            "Page load",
            [
                "user.json",
                "Starts at 610 ms",
                "Lasts 240 ms",
                "Ends at 850 ms",
            ],
        ),
        (
            "Right to left",
            [
                "app.js",
                "Starts at 192 ms",
                "Lasts 410 ms",
                "Ends at 602 ms",
            ],
        ),
    ];
    for (variant, times) in shown {
        let mut rt = App::new(gallery::spec())
            .playground(gallery::playground())
            .headless_runtime((1240.0, 780.0), Env::new(false, 1.0));
        rt.frame(0.0);
        rt.open_playground("Lists/Waterfall", Some(variant));
        rt.frame(FRAME);
        let [axis_x, _, axis_width, _] = rt.playground_element("axis").unwrap().rect;
        assert_eq!(axis_width, 360.0, "{variant}");
        // From the edge the axis starts at, as the window is laid out.
        let place = |key: &str| {
            let [x, _, width, _] = rt.playground_element(key).unwrap().rect;
            match variant {
                "Right to left" => (axis_x + axis_width - x - width, width),
                _ => (x - axis_x, width),
            }
        };
        for (file, start, lasts) in [
            ("index.html", 0.0, 180.0),
            ("app.css", 190.0, 96.0),
            ("app.js", 192.0, 410.0),
        ] {
            let (offset, width) = place(&format!("bar/{file}"));
            let near = |a: f32, b: f32| (a - b).abs() <= 1.0;
            assert!(
                near(offset, points(start)) && near(width, points(lasts)),
                "{variant}: {file} is {width} wide at {offset}"
            );
        }
        // It takes 1 ms at the very end, a third of a point. It is wide enough to see, and it
        // stays on the axis.
        let (offset, width) = place("bar/favicon.ico");
        assert_eq!(width, 2.0, "{variant}");
        assert!((offset - 358.0).abs() <= 0.1, "{variant}: {offset}");
        for (text, at) in [("0 sec", 0.0), ("0.4 sec", 400.0), ("0.8 sec", 800.0)] {
            let (offset, _) = place(&format!("tick/{text}"));
            assert!(
                (offset - points(at)).abs() <= 1.0,
                "{variant}: {text} at {offset}"
            );
        }
        rt.playground_trigger('r');
        for _ in 0..(6.0 / FRAME) as usize {
            rt.frame(FRAME);
        }
        let inside = format!("{}/", rt.playground_element("times").unwrap().path);
        let lines: Vec<String> = (rt.elements().into_iter())
            .filter(|e| e.path.starts_with(&inside) && !e.exiting)
            .filter_map(|e| e.text)
            .collect();
        assert_eq!(lines, times, "{variant}");
    }
}
