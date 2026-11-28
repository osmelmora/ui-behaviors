use rune::{Cx, El, Env, Runtime, Tx, col, el, text};
use rune_ui_behaviors::testing::{
    ExpectedEdge, ExpectedOption, FocusModel, ListboxPattern, Pattern, PatternError, TypeaheadStep,
    check_pattern,
};
use rune_ui_behaviors::{
    NativeListbox, NativeState, RowHeight, VirtualListbox, VirtualState, lens,
};
use ui_behaviors::{Item, Listbox};

const ROW_HEIGHT: f32 = 28.0;

const FRUIT: [(&str, bool); 5] = [
    ("Apple", true),
    ("Apricot", false),
    ("Banana", true),
    ("Blueberry", true),
    ("Cherry", true),
];

struct Fruit {
    name: &'static str,
    enabled: bool,
}

impl Item for Fruit {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.name
    }
    fn label(&self) -> &str {
        self.name
    }
    fn disabled(&self) -> bool {
        !self.enabled
    }
}

#[derive(Clone, Copy)]
enum Mode {
    Native,
    Virtual,
    VirtualMulti,
}

struct App {
    rows: Vec<Fruit>,
    mounted: NativeState<&'static str>,
    windowed: VirtualState<&'static str>,
    mode: Mode,
}

fn row(_: &App, row: &rune_ui_behaviors::RowView<'_, &'static str>) -> El {
    text(row.label.to_string()).h(ROW_HEIGHT)
}

fn native() -> NativeListbox<App, Vec<Fruit>> {
    NativeListbox::new("fruit", lens!(App => rows, mounted)).row(row)
}

fn virtualized() -> VirtualListbox<App, Vec<Fruit>> {
    VirtualListbox::new(
        "fruit",
        lens!(App => rows, windowed),
        RowHeight::fixed(ROW_HEIGHT).unwrap(),
    )
    .row(row)
}

fn sentinel(key: &str, label: &str) -> El {
    el().key(key)
        .label(label)
        .role("button")
        .focusable(true)
        .size(80.0, 28.0)
}

fn view(s: &App, cx: &mut Cx<App>) -> El {
    let host = col().size(220.0, 3.0 * ROW_HEIGHT);
    let list = match s.mode {
        Mode::Native => native().view(s, cx, host, "Fruit"),
        Mode::Virtual | Mode::VirtualMulti => virtualized().view(s, cx, host, "Fruit"),
    };
    col()
        .size(240.0, 180.0)
        .child(sentinel("before", "Before"))
        .child(list)
        .child(sentinel("after", "After"))
}

fn poll(s: &mut App, now: f64, tx: &mut Tx) -> bool {
    virtualized().poll(s, now, tx)
}

fn fixture(mode: Mode) -> Runtime<App> {
    let rows = FRUIT.map(|(name, enabled)| Fruit { name, enabled }).into();
    let app = App {
        rows,
        mounted: NativeState::single(None, false),
        windowed: match mode {
            Mode::VirtualMulti => Listbox::multi(false).into(),
            _ => Listbox::single(false).into(),
        },
        mode,
    };
    let mut rt = Runtime::new(app, view, (240.0, 180.0), Env::default());
    // The sentinels are buttons: Tab visits them on every platform only with full keyboard access.
    rt.set_full_keyboard_access(true);
    rt.poll = Some(poll);
    rt.frame(0.0);
    rt
}

fn typed(text: &str, after_pause: bool, expect: &str) -> TypeaheadStep {
    TypeaheadStep {
        text: text.into(),
        after_pause,
        expect: expect.into(),
    }
}

fn pattern(focus: FocusModel) -> ListboxPattern {
    ListboxPattern {
        listbox_key: "fruit".into(),
        before_key: "before".into(),
        after_key: "after".into(),
        name: "Fruit".into(),
        focus,
        edge: ExpectedEdge::Wrap,
        options: FRUIT
            .iter()
            .map(|&(name, enabled)| ExpectedOption {
                name: name.into(),
                enabled,
            })
            .collect(),
        follows_focus: false,
        page_down_from_first_name: Some("Banana".into()),
        typeahead: vec![
            typed("b", false, "Banana"),
            typed("b", false, "Blueberry"),
            typed("c", true, "Cherry"),
            typed("b", false, "Cherry"),
            typed("b", true, "Banana"),
            typed("l", false, "Blueberry"),
            typed("a", true, "Apple"),
        ],
    }
}

#[test]
fn native_listbox_passes_the_single_listbox_pattern() {
    let mut rt = fixture(Mode::Native);
    let report = check_pattern(
        &mut rt,
        Pattern::SingleListbox(pattern(FocusModel::RovingItems)),
    )
    .unwrap();
    assert!(report.assertions > 100, "{} assertions", report.assertions);
}

#[test]
fn virtual_listbox_passes_the_single_listbox_pattern() {
    let mut rt = fixture(Mode::Virtual);
    let report = check_pattern(
        &mut rt,
        Pattern::SingleListbox(pattern(FocusModel::ActiveDescendant)),
    )
    .unwrap();
    assert!(report.assertions > 100, "{} assertions", report.assertions);
}

#[test]
fn the_pattern_fails_a_listbox_that_breaks_it() {
    let mut rt = fixture(Mode::Virtual);
    let mut clamped = pattern(FocusModel::ActiveDescendant);
    clamped.edge = ExpectedEdge::Clamp;
    let err = check_pattern(&mut rt, Pattern::SingleListbox(clamped)).unwrap_err();
    assert!(
        matches!(&err, PatternError::Assertion { step, .. } if step == "Up at the first option: active option"),
        "{err:?}"
    );
}

#[test]
fn multi_select_virtual_listbox_passes_the_multi_listbox_pattern() {
    let mut rt = fixture(Mode::VirtualMulti);
    let report = check_pattern(
        &mut rt,
        Pattern::MultiListbox(pattern(FocusModel::ActiveDescendant)),
    )
    .unwrap();
    assert!(report.assertions > 200, "{} assertions", report.assertions);
}

#[test]
fn the_multi_pattern_fails_a_single_select_listbox() {
    let mut rt = fixture(Mode::Virtual);
    let err = check_pattern(
        &mut rt,
        Pattern::MultiListbox(pattern(FocusModel::ActiveDescendant)),
    )
    .unwrap_err();
    assert!(
        matches!(&err, PatternError::Assertion { step, .. } if step == "listbox: multiselectable"),
        "{err:?}"
    );
}

#[test]
fn the_single_pattern_fails_a_multi_select_listbox() {
    let mut rt = fixture(Mode::VirtualMulti);
    let err = check_pattern(
        &mut rt,
        Pattern::SingleListbox(pattern(FocusModel::ActiveDescendant)),
    )
    .unwrap_err();
    assert!(
        matches!(&err, PatternError::Assertion { step, .. } if step == "listbox: multiselectable"),
        "{err:?}"
    );
}
