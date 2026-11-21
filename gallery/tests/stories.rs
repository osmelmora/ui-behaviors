//! Every story's every variant, headless: on the Playground's stage with its R replay, and in the
//! reader's reports, whose pattern verdicts must be the ones known for this Rune revision.

use std::time::Duration;

use behaviors_rune::testing::{MissingSemantics, PatternError, PatternReport};
use gallery::reader::{self, Verdict};
use gallery::script;
use rune::{App, Env};

use MissingSemantics::*;

/// What each variant's pattern verdict must be.
#[derive(Debug, PartialEq)]
enum Expect {
    /// Every check passes and nothing is missing.
    Pass,
    /// Every check passes; these kinds of property are missing, each once, in the order the
    /// checker first meets them.
    Missing(&'static [MissingSemantics]),
    /// The variant runs no check.
    Skipped,
}

use Expect::*;

const COMBOBOX: &[MissingSemantics] = &[
    UnseenOutsidePress,
    PressToOpen,
    AutoComplete,
    Controls,
    HasPopup,
    FieldComboboxRole,
];
const SELECT: &[MissingSemantics] = &[HasPopup, Controls, ExpandedWhileOpen];
const SUBMENU: &[MissingSemantics] = &[HasPopup, ExpandedWhileOpen, Owns];
const DIALOG: &[MissingSemantics] = &[ExpandedWhileOpen, HasPopup];

const VERDICTS: &[(&str, &str, Expect)] = &[
    ("Navigation/Tabs", "Automatic", Missing(&[Controls])),
    ("Navigation/Tabs", "Manual", Missing(&[Controls])),
    ("Navigation/Tabs", "Right to left", Missing(&[Controls])),
    (
        "Navigation/Tabs",
        "Vertical",
        Missing(&[Controls, Orientation]),
    ),
    ("Inputs/Slider", "Volume", Missing(&[Orientation])),
    ("Inputs/Slider", "Price range", Missing(&[Orientation])),
    ("Inputs/Slider", "Right to left", Missing(&[Orientation])),
    ("Inputs/Combobox", "Strict", Missing(COMBOBOX)),
    ("Inputs/Combobox", "Inline completion", Missing(COMBOBOX)),
    ("Inputs/Select", "Coffee", Missing(SELECT)),
    ("Inputs/Select", "Sold out value", Missing(SELECT)),
    ("Lists/Native listbox", "Single", Pass),
    ("Lists/Native listbox", "Banana selected", Pass),
    ("Lists/Virtual listbox", "Single", Pass),
    (
        "Lists/Virtual listbox",
        "Multiple",
        Missing(&[Multiselectable]),
    ),
    ("Lists/Tree", "Single", Missing(&[SiblingPosition])),
    (
        "Lists/Tree",
        "Multiple",
        Missing(&[Multiselectable, SiblingPosition]),
    ),
    ("Lists/Tree", "Right to left", Missing(&[SiblingPosition])),
    ("Lists/Tree", "Ten thousand rows", Skipped),
    ("Menus/Menu button", "Left to right", Missing(SUBMENU)),
    ("Menus/Menu button", "Right to left", Missing(SUBMENU)),
    (
        "Menus/Context menu",
        "Over an area",
        Missing(&[ContextMenuSwitch]),
    ),
    ("Overlays/Dialog", "Dialog", Missing(DIALOG)),
    ("Overlays/Dialog", "Alert dialog", Missing(DIALOG)),
    (
        "Overlays/Dialog",
        "Select inside",
        Missing(&[ParentModalHidden, HasPopup, Controls, ExpandedWhileOpen]),
    ),
    (
        "Overlays/Popover",
        "Flow",
        Missing(&[UnseenOutsidePress, HasPopup, Controls]),
    ),
    (
        "Overlays/Tooltip",
        "Two triggers",
        Missing(&[TooltipReadOnce]),
    ),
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
            match (&report.verdict, expected) {
                (Verdict::Checked(Ok(_)), Pass) | (Verdict::Skipped(_), Skipped) => {}
                (
                    Verdict::Checked(Err(PatternError::UnsupportedSemantics(r))),
                    Missing(kinds_expected),
                ) => {
                    assert_eq!(kinds(r), kinds_expected.to_vec(), "{what}")
                }
                (other, expected) => panic!("{what}: {other:?}, expected {expected:?}"),
            }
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
