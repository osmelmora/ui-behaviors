use rune::{Cx, El, KeyEvent, LiveRegion, Tx, col, row, text};
use rune_ui_behaviors::testing::{ExpectedInlineValue, InlineEditPattern, Pattern};
use rune_ui_behaviors::{InlineEdit, InlineEditState, lens};

use crate::look::{self, Pal};
use crate::script::{Press, Step};
use crate::staged;
use crate::story::{Def, Slot, Variant};

/// One value of the story: the title first, then the names.
struct Field {
    /// What the input is named while this value is edited.
    name: &'static str,
    text: &'static str,
    editable: bool,
    /// The app refuses to leave it empty.
    required: bool,
}

const FIELDS: [Field; 4] = [
    Field {
        name: "Title",
        text: "Night crew",
        editable: true,
        required: false,
    },
    Field {
        name: "Lead",
        text: "Ada",
        editable: true,
        required: true,
    },
    Field {
        name: "Second",
        text: "Grace",
        editable: true,
        required: false,
    },
    Field {
        name: "Owner",
        text: "Edsger",
        editable: false,
        required: false,
    },
];

const TITLE: usize = 0;
const REFUSAL: &str = "The lead needs a name.";

pub struct InlineEditStory {
    values: [String; FIELDS.len()],
    edit: InlineEditState<usize>,
    refused: bool,
    saves: usize,
    app_keys: usize,
    default_presses: usize,
    slot: Slot,
}

staged!(InlineEditStory);

fn crew() -> InlineEditStory {
    InlineEditStory {
        values: FIELDS.map(|f| f.text.to_owned()),
        edit: InlineEditState::new(),
        refused: false,
        saves: 0,
        app_keys: 0,
        default_presses: 0,
        slot: Slot::default(),
    }
}

fn save(s: &mut InlineEditStory, i: usize, text: &str, tx: &mut Tx) -> bool {
    s.saves += 1;
    s.refused = FIELDS[i].required && text.is_empty();
    if s.refused {
        tx.announce(REFUSAL, LiveRegion::Assertive);
        return false;
    }
    s.values[i] = text.to_owned();
    true
}

fn font(i: usize) -> rune::TextStyle {
    if i == TITLE { look::TITLE } else { look::BODY }
}

fn editor(p: Pal, i: usize) -> InlineEdit<InlineEditStory, usize> {
    InlineEdit::new(
        "crew",
        lens!(InlineEditStory => edit),
        |s: &InlineEditStory, &i| s.values[i].clone(),
        |s: &mut InlineEditStory, &i, text, _, tx| save(s, i, text, tx),
    )
    .editable(|_, &i| FIELDS[i].editable)
    .label(|_, &i| FIELDS[i].name.to_owned())
    .text_style(font(i))
    .field(move |_, field| look::field(p, field).w(240.0))
    .on_end(|s: &mut InlineEditStory, _, _, _| s.refused = false)
}

/// A value, or the field in its place, whose text starts where the value's does.
fn value(p: Pal, s: &InlineEditStory, cx: &Cx<InlineEditStory>, i: usize) -> El {
    let edit = editor(p, i);
    if let Some(input) = edit.input(s, cx, &i) {
        return input;
    }
    let words = match s.values[i].as_str() {
        "" => "Unnamed",
        value => value,
    };
    let ink = if FIELDS[i].editable { p.text } else { p.faint };
    let shown = row()
        .role(if i == TITLE { "heading" } else { "listitem" })
        .w(240.0)
        .h(look::CONTROL)
        .px(8.0)
        .center_y()
        .radius(look::RADIUS)
        .focus_ring(2.0, 0.0, p.accent)
        .child(text(words.to_owned()).font(font(i)).color(ink));
    let shown = match FIELDS[i].editable {
        true => shown.hover(p.hover),
        false => shown,
    };
    edit.value(s, cx, &i, shown)
}

fn view(s: &InlineEditStory, cx: &mut Cx<InlineEditStory>) -> El {
    let p = look::pal(cx);
    let names = col()
        .role("list")
        .label("Names")
        .children((TITLE + 1..FIELDS.len()).map(|i| value(p, s, cx, i)));
    let crew = col()
        .key("crew")
        .gap(6.0)
        .child(value(p, s, cx, TITLE))
        .child(names)
        .on_key(|s: &mut InlineEditStory, _: &KeyEvent, _: &mut Tx| {
            s.app_keys += 1;
            false
        });
    let default = look::button(p, &format!("Default button, pressed {}", s.default_presses))
        .w(200.0)
        .key("default")
        .role("button")
        .label(s.default_presses.to_string())
        .default_button()
        .on_press(|s: &mut InlineEditStory| s.default_presses += 1);
    look::page(p, "Inline edit", "A title and a list of names, edited where they're shown. Enter, F2 or a double click edits the text, and typing starts over. Enter, Tab and leaving the field save, and Escape puts the text back. Ada's name can't be left empty, and Edsger's can't be edited.")
        .child(row().child(look::stop::<InlineEditStory>(p, "before", "Before")))
        .child(crew)
        .child(look::caption(p, if s.refused { REFUSAL } else { "" }))
        .child(row().child(look::stop::<InlineEditStory>(p, "after", "After")))
        .child(row().child(default))
        .child(
            look::readouts()
                .child(look::readout(p, "saves", "Saves", s.saves))
                .child(look::readout(
                    p,
                    "app-keys",
                    "Keys that reached the app",
                    s.app_keys,
                )),
        )
}

fn pattern(s: &InlineEditStory) -> Pattern {
    let values = FIELDS.iter().enumerate().map(|(i, f)| ExpectedInlineValue {
        key: format!("crew/value/{i}"),
        role: if i == TITLE { "heading" } else { "list-item" }.into(),
        text: s.values[i].clone(),
        input_name: f.name.into(),
        editable: f.editable,
        refuses: f.required.then(String::new),
    });
    Pattern::InlineEdit(Box::new(InlineEditPattern {
        values: values.collect(),
        input_key: "crew/input".into(),
        multiline: false,
        hint: "Press Enter to edit".into(),
        action: "Edit".into(),
        texts: ["Day crew".into(), "Zoë".into()],
        before_key: "before".into(),
        after_key: "after".into(),
        saves_key: "saves".into(),
        keys_key: "app-keys".into(),
        default_button_key: "default".into(),
    }))
}

const SCRIPT: &[Step] = &[
    Step::key(Press::Tab, "Tab to the title"),
    Step::key(Press::Enter, "Enter edits it, selected"),
    Step::key(Press::End, "End goes after it"),
    Step::key(Press::Text("s"), "Type s"),
    Step::key(Press::Enter, "Enter saves"),
    Step::key(Press::Tab, "Tab to Ada"),
    Step::key(Press::Text("I"), "I starts over"),
    Step::key(Press::Text("d"), "d"),
    Step::key(Press::Text("a"), "a"),
    Step::key(Press::Tab, "Tab saves"),
    Step::key(Press::Enter, "Enter edits it"),
    Step::key(Press::Backspace, "Backspace empties it"),
    Step::key(Press::Enter, "An empty lead is refused"),
    Step::key(Press::Escape, "Escape puts Ida back"),
    Step::key(Press::Tab, "Tab to Grace"),
    Step::key(Press::Tab, "Tab skips Edsger"),
];

pub static DEF: Def<InlineEditStory> = Def {
    path: "Inputs/Inline edit",
    init: crew,
    view,
    poll: None,
    size: (720.0, 520.0),
    widget: "crew",
    variants: &[Variant {
        name: "Crew",
        apply: |_| {},
        start: "before",
        script: SCRIPT,
        pattern: Some(pattern),
    }],
};
