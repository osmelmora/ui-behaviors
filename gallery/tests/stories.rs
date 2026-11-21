//! Every story's every variant, headless: on the Playground's stage with its R replay, and in the
//! reader's reports, whose pattern verdicts must be the ones known for this Rune revision.

use std::time::Duration;

use behaviors_rune::testing::{MissingSemantics, PatternError};
use gallery::reader::{self, Verdict};
use gallery::script;
use rune::{App, Env};

use MissingSemantics::*;

/// What `check_pattern` says of each variant: `None` passes outright, `Some` lists the kinds
/// of property Rune can't express, each once, in the order the checker first meets it.
const VERDICTS: &[(&str, &str, Option<&[MissingSemantics]>)] = &[
    ("Navigation/Tabs", "Automatic", Some(&[Controls])),
    (
        "Inputs/Select",
        "Coffee",
        Some(&[HasPopup, Controls, ExpandedWhileOpen]),
    ),
    ("Lists/Native listbox", "Single", None),
    ("Lists/Virtual listbox", "Single", None),
    ("Inputs/Slider", "Volume", Some(&[Orientation])),
    (
        "Menus/Menu button",
        "Left to right",
        Some(&[HasPopup, ExpandedWhileOpen, Owns]),
    ),
    (
        "Menus/Context menu",
        "Over an area",
        Some(&[ContextMenuSwitch]),
    ),
    (
        "Overlays/Dialog",
        "Dialog",
        Some(&[ExpandedWhileOpen, HasPopup]),
    ),
    (
        "Overlays/Popover",
        "Flow",
        Some(&[UnseenOutsidePress, HasPopup, Controls]),
    ),
    ("Overlays/Tooltip", "Two triggers", Some(&[TooltipReadOnce])),
    ("Lists/Tree", "Single", Some(&[SiblingPosition])),
    (
        "Inputs/Combobox",
        "Strict",
        Some(&[
            UnseenOutsidePress,
            PressToOpen,
            AutoComplete,
            Controls,
            HasPopup,
            FieldComboboxRole,
        ]),
    ),
];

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
            let verdict = match &report.verdict {
                Verdict::Checked(Ok(_)) => None,
                Verdict::Checked(Err(PatternError::UnsupportedSemantics(r))) => {
                    let mut kinds = Vec::new();
                    for u in &r.unsupported {
                        if !kinds.contains(&u.semantics) {
                            kinds.push(u.semantics);
                        }
                    }
                    Some(kinds)
                }
                other => panic!("{what}: {other:?}"),
            };
            let expected = VERDICTS
                .iter()
                .find(|(path, variant, _)| *path == entry.path() && *variant == name)
                .unwrap_or_else(|| panic!("{what}: no expected verdict"))
                .2
                .map(<[MissingSemantics]>::to_vec);
            assert_eq!(verdict, expected, "{what}");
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
