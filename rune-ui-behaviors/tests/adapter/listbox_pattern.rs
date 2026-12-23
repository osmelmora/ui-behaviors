use rune::rune_json::Value;
use rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, Tx, col, el, text};
use rune_ui_behaviors::testing::{
    ExpectedEdge, ExpectedOption, FocusModel, ListboxPattern, Pattern, PatternError, TypeaheadStep,
    check_pattern,
};
use rune_ui_behaviors::{
    NativeListbox, NativeState, RowHeight, VirtualListbox, VirtualState, lens,
};
use ui_behaviors::{Item, Listbox, RowKind};

const ROW_HEIGHT: f32 = 28.0;

const FRUIT: [(&str, bool); 5] = [
    ("Apple", true),
    ("Apricot", false),
    ("Banana", true),
    ("Blueberry", true),
    ("Cherry", true),
];

const GROUPED: [(&str, bool, RowKind); 9] = [
    ("Pome", true, RowKind::GroupHeader),
    ("Apple", true, RowKind::Choice),
    ("Quince", true, RowKind::Choice),
    ("Pear", false, RowKind::Choice),
    ("Line", true, RowKind::Separator),
    ("Berries", true, RowKind::GroupHeader),
    ("Blueberry", true, RowKind::Choice),
    ("Rule", true, RowKind::Separator),
    ("Banana", true, RowKind::Choice),
];

struct Fruit {
    name: &'static str,
    label: &'static str,
    enabled: bool,
    kind: RowKind,
}

impl Item for Fruit {
    type Key = &'static str;
    fn key(&self) -> &'static str {
        self.name
    }
    fn label(&self) -> &str {
        self.label
    }
    fn disabled(&self) -> bool {
        !self.enabled
    }
    fn row_kind(&self) -> RowKind {
        self.kind
    }
}

fn fruit() -> Vec<Fruit> {
    FRUIT
        .map(|(name, enabled)| Fruit {
            name,
            label: name,
            enabled,
            kind: RowKind::Choice,
        })
        .into()
}

fn grouped() -> Vec<Fruit> {
    GROUPED
        .map(|(name, enabled, kind)| Fruit {
            name,
            label: name,
            enabled,
            kind,
        })
        .into()
}

fn expected(rows: &[Fruit]) -> Vec<ExpectedOption> {
    let mut group = None;
    let mut options = Vec::new();
    for row in rows {
        match row.kind {
            RowKind::GroupHeader => group = Some(row.label.to_owned()),
            RowKind::Separator => group = None,
            RowKind::Choice => options.push(ExpectedOption {
                name: row.label.into(),
                enabled: row.enabled,
                group: group.clone(),
            }),
        }
    }
    options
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
    fixture_of(mode, fruit())
}

fn fixture_of(mode: Mode, rows: Vec<Fruit>) -> Runtime<App> {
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
    // Rune mounts a virtual list's rows past its view a few a frame after the first frame.
    for _ in 0..8 {
        rt.frame(1.0 / 60.0);
    }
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
        options: expected(&fruit()),
        virtual_rows: focus == FocusModel::ActiveDescendant,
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

fn typeahead_passes_over_headers(focus: FocusModel) -> ListboxPattern {
    ListboxPattern {
        options: expected(&grouped()),
        page_down_from_first_name: Some("Quince".into()),
        typeahead: vec![
            typed("b", false, "Blueberry"),
            typed("b", false, "Banana"),
            typed("p", true, "Banana"),
            typed("q", true, "Quince"),
            typed("a", true, "Apple"),
        ],
        ..pattern(focus)
    }
}

#[test]
fn a_grouped_native_listbox_passes_the_single_listbox_pattern() {
    let mut rt = fixture_of(Mode::Native, grouped());
    let pattern = Pattern::SingleListbox(typeahead_passes_over_headers(FocusModel::RovingItems));
    let report = check_pattern(&mut rt, pattern).unwrap();
    assert!(report.assertions > 100, "{} assertions", report.assertions);
}

#[test]
fn a_grouped_virtual_listbox_passes_the_single_listbox_pattern() {
    let mut rt = fixture_of(Mode::Virtual, grouped());
    let pattern =
        Pattern::SingleListbox(typeahead_passes_over_headers(FocusModel::ActiveDescendant));
    let report = check_pattern(&mut rt, pattern).unwrap();
    assert!(report.assertions > 100, "{} assertions", report.assertions);
}

#[test]
fn a_grouped_virtual_listbox_passes_the_multi_listbox_pattern() {
    let mut rt = fixture_of(Mode::VirtualMulti, grouped());
    let pattern =
        Pattern::MultiListbox(typeahead_passes_over_headers(FocusModel::ActiveDescendant));
    let report = check_pattern(&mut rt, pattern).unwrap();
    assert!(report.assertions > 200, "{} assertions", report.assertions);
}

fn focused(rt: &Runtime<App>) -> Option<String> {
    rt.elements()
        .into_iter()
        .find(|e| e.focused)
        .and_then(|e| e.key)
}

fn press(rt: &mut Runtime<App>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    rt.frame(1.0 / 60.0);
}

fn header(name: &'static str) -> Fruit {
    Fruit {
        name,
        label: name,
        enabled: true,
        kind: RowKind::GroupHeader,
    }
}

#[test]
fn a_focused_native_option_keeps_focus_as_a_header_above_it_comes_and_goes() {
    let mut rt = fixture(Mode::Native);
    press(&mut rt, Key::Tab);
    press(&mut rt, Key::Tab);
    press(&mut rt, Key::Down);
    assert_eq!(focused(&rt).as_deref(), Some("fruit/row/Banana"));

    rt.update(|s, _| s.rows.insert(0, header("Fruit")));
    rt.frame(1.0 / 60.0);
    assert_eq!(focused(&rt).as_deref(), Some("fruit/row/Banana"));
    press(&mut rt, Key::Down);
    assert_eq!(focused(&rt).as_deref(), Some("fruit/row/Blueberry"));

    rt.update(|s, _| {
        s.rows.remove(0);
    });
    rt.frame(1.0 / 60.0);
    assert_eq!(focused(&rt).as_deref(), Some("fruit/row/Blueberry"));
    press(&mut rt, Key::Down);
    assert_eq!(focused(&rt).as_deref(), Some("fruit/row/Cherry"));
}

fn named<'t>(node: &'t Value, name: &str) -> Vec<&'t Value> {
    let mut found: Vec<&Value> = node["children"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|child| named(child, name))
        .collect();
    if node["name"] == name {
        found.insert(0, node);
    }
    found
}

#[test]
fn a_native_header_with_no_option_after_it_is_drawn_and_reads_nothing() {
    let mut rows = grouped();
    let berries = rows.iter().position(|row| row.name == "Berries").unwrap();
    rows.insert(berries, header("Citrus"));
    rows.push(header("Nuts"));
    let rt = fixture_of(Mode::Native, rows);
    let tree = rt.accessibility_json();
    for empty in ["Citrus", "Nuts"] {
        assert_eq!(named(&tree, empty), Vec::<&Value>::new(), "{empty}");
        let key = format!("fruit/row/{empty}");
        let drawn = rt
            .elements()
            .into_iter()
            .find(|e| e.key == Some(key.clone()));
        assert!(drawn.is_some_and(|e| e.rect[3] > 0.0), "{empty} is drawn");
    }
    for group in ["Pome", "Berries"] {
        assert_eq!(named(&tree, group)[0]["role"], "group", "{group}");
    }
}

#[test]
fn two_groups_that_share_a_label_pass_as_two_groups() {
    let fruit = |name, kind| Fruit {
        name,
        label: name,
        enabled: true,
        kind,
    };
    let fruit_header = |name| Fruit {
        name,
        label: "Fruit",
        enabled: true,
        kind: RowKind::GroupHeader,
    };
    let rows = || {
        vec![
            fruit_header("Pome fruit"),
            fruit("Apple", RowKind::Choice),
            fruit("Quince", RowKind::Choice),
            fruit("Line", RowKind::Separator),
            fruit_header("Berry fruit"),
            fruit("Blueberry", RowKind::Choice),
            fruit("Banana", RowKind::Choice),
        ]
    };
    for (mode, focus) in [
        (Mode::Native, FocusModel::RovingItems),
        (Mode::Virtual, FocusModel::ActiveDescendant),
    ] {
        let mut rt = fixture_of(mode, rows());
        let pattern = ListboxPattern {
            options: expected(&rows()),
            page_down_from_first_name: Some("Quince".into()),
            typeahead: vec![
                typed("b", false, "Blueberry"),
                typed("b", false, "Banana"),
                typed("q", true, "Quince"),
                typed("a", true, "Apple"),
            ],
            ..pattern(focus)
        };
        let report = check_pattern(&mut rt, Pattern::SingleListbox(pattern));
        assert!(report.is_ok(), "{focus:?}: {report:?}");
    }
}
