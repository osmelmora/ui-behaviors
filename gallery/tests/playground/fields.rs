//! A text field draws its line of text in its middle, as a native text field does. Each story
//! with a text field replays every variant's script on the Playground's stage, and after each
//! step the focused field's caret line, which spans its line of text, sits centred in the field.

use gallery::script;
use rune::{App, Env, Runtime};

const FRAME: f64 = 1.0 / 60.0;

/// How far a line's middle may sit from its field's middle, in points.
const TOLERANCE: f32 = 0.5;

const STORIES_WITH_FIELDS: &[&str] = &[
    "Inputs/Number input",
    "Inputs/Field",
    "Inputs/Inline edit",
    "Inputs/Combobox",
    "Inputs/Autocomplete",
    "Inputs/Async combobox",
    "Inputs/Command",
    "Pickers/DatePicker",
    "Pickers/Color picker",
    "Overlays/Popover",
];

fn stage(path: &str, variant: &str) -> Runtime<gallery::Root> {
    let mut rt = App::new(gallery::spec())
        .playground(gallery::playground())
        .headless_runtime((1240.0, 780.0), Env::new(false, 1.0));
    rt.frame(0.0);
    rt.open_playground(path, Some(variant));
    rt.playground_trigger('r');
    rt
}

#[test]
fn every_text_field_draws_its_line_in_its_middle() {
    let mut off_centre = Vec::new();
    for &path in STORIES_WITH_FIELDS {
        let entry = gallery::stories::all()
            .into_iter()
            .find(|e| e.path() == path)
            .expect("the story");
        let mut checked = 0;
        for (variant, name) in entry.variant_names().into_iter().enumerate() {
            let steps = entry.script(variant);
            let mut rt = stage(path, name);
            let mut ran = 0.0;
            for (step, at) in steps.iter().zip(script::times(steps)) {
                while ran < at + 0.3 {
                    rt.frame(FRAME);
                    ran += FRAME;
                }
                let focused = rt.elements().into_iter().find(|e| e.focused);
                let Some(field) = focused
                    .and_then(|e| e.key)
                    .and_then(|key| rt.playground_element(&key))
                else {
                    continue;
                };
                let Some(line) = field.caret else {
                    continue;
                };
                checked += 1;
                let off = (line[1] + line[3] / 2.0) - (field.rect[1] + field.rect[3] / 2.0);
                if off.abs() > TOLERANCE {
                    off_centre.push(format!(
                        "{path}, {name}, after \"{}\": {:?}'s line {line:?} sits {off:+.2} \
                         points from the middle of its rect {:?}",
                        step.label,
                        field.key.as_deref().unwrap_or("?"),
                        field.rect,
                    ));
                }
            }
        }
        assert!(checked > 0, "{path}: its scripts focus a text field");
    }
    assert!(
        off_centre.is_empty(),
        "{} text field states draw their line off the middle:\n{}",
        off_centre.len(),
        off_centre.join("\n")
    );
}
