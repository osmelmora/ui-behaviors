mod common;

use behaviors::combobox::{Combobox as Machine, Config, Filter, Value};
use behaviors_rune::ComboboxState;
use behaviors_rune::testing::{
    ComboboxDialog, ComboboxFixture, ComboboxPattern, ExpectedOption, FilterCase, InlineCase,
    MissingSemantics, Pattern, PatternError, PatternReport, check_pattern,
};
use common::FRUIT;
use common::combobox::*;

const STRICT: Config = Config {
    allow_custom_value: false,
    inline: false,
    auto_highlight: false,
    filter: Filter::Contains,
};

const COMBOBOX_GAPS: [MissingSemantics; 6] = [
    MissingSemantics::UnseenOutsidePress,
    MissingSemantics::PressToOpen,
    MissingSemantics::AutoComplete,
    MissingSemantics::Controls,
    MissingSemantics::HasPopup,
    MissingSemantics::FieldComboboxRole,
];

fn unsupported(result: Result<PatternReport, PatternError>) -> PatternReport {
    match result {
        Err(PatternError::UnsupportedSemantics(report)) => report,
        other => panic!("expected the pinned gaps, got {other:?}"),
    }
}

fn missing(report: &PatternReport) -> Vec<MissingSemantics> {
    report.unsupported.iter().map(|u| u.semantics).collect()
}

fn case(text: &str, listed: &[&str], announcement: Option<&str>) -> FilterCase {
    FilterCase {
        text: text.to_owned(),
        listed: listed.iter().map(|name| (*name).to_owned()).collect(),
        announcement: announcement.map(str::to_owned),
    }
}

fn fruit_fixture(dialog: bool) -> ComboboxFixture {
    let around = |name: &str| match dialog {
        true => format!("settings/{name}"),
        false => name.to_owned(),
    };
    ComboboxFixture {
        combobox_key: "fruit/box".into(),
        field_key: "fruit".into(),
        list_key: "fruit-popup".into(),
        before_key: around("before"),
        after_key: around("after"),
        name: "Fruit".into(),
        trigger_key: Some("fruit/trigger".into()),
        clear_key: Some("fruit/clear".into()),
        outside_key: around("outside"),
        keeps_focus_key: around("keeps-focus"),
        log_key: around("log"),
        dialog: dialog.then(|| ComboboxDialog {
            trigger_key: "settings".into(),
            title: "Settings".into(),
        }),
    }
}

fn fruit_pattern(config: Config, dialog: bool) -> ComboboxPattern {
    ComboboxPattern {
        fixture: fruit_fixture(dialog),
        options: FRUIT
            .map(|(name, enabled)| ExpectedOption {
                name: name.into(),
                enabled,
            })
            .into(),
        allow_custom_value: config.allow_custom_value,
        auto_highlight: config.auto_highlight,
        filtering: vec![
            case("b", &["Banana", "Blueberry"], Some("2 results")),
            case("an", &["Banana"], Some("1 result")),
            case("AP", &["Apple", "Apricot"], Some("2 results")),
            case("e", &["Apple", "Blueberry", "Cherry"], Some("3 results")),
            case("rr", &["Blueberry", "Cherry"], Some("2 results")),
            case("ch", &["Cherry"], Some("1 result")),
            case("che", &["Cherry"], None),
        ],
        no_match: "zz".into(),
        inline: config.inline.then(|| InlineCase {
            typed: "b".into(),
            shown: "banana".into(),
            next: "l".into(),
            next_shown: "blueberry".into(),
        }),
        virtual_rows: false,
        page_down_from_first: "Cherry".into(),
    }
}

fn check_fruit(config: Config, place: Place) -> PatternReport {
    let mut app = app(config, Value::Empty);
    app.place = place;
    let mut rt = runtime(app);
    let pattern = fruit_pattern(config, place == Place::Dialog);
    unsupported(check_pattern(&mut rt, Pattern::Combobox(Box::new(pattern))))
}

fn towns_containing(text: &str) -> Vec<String> {
    (0..TOWNS)
        .map(town_name)
        .filter(|name| name.contains(text))
        .collect()
}

fn town_case(text: &str, announcement: Option<&str>) -> FilterCase {
    FilterCase {
        text: text.to_owned(),
        listed: towns_containing(text),
        announcement: announcement.map(str::to_owned),
    }
}

fn check_towns(config: Config) -> PatternReport {
    let mut app = app(STRICT, Value::Empty);
    let town = Machine::new(&app.towns, Value::Empty, config).expect("no value");
    app.town = ComboboxState::new(town);
    app.town_rows = Rows::Virtual;
    let mut rt = runtime(app);
    let pattern = ComboboxPattern {
        fixture: ComboboxFixture {
            combobox_key: "town/box".into(),
            field_key: "town".into(),
            list_key: "town-popup".into(),
            before_key: "city".into(),
            after_key: "hint".into(),
            name: "Town".into(),
            trigger_key: None,
            clear_key: None,
            outside_key: "outside".into(),
            keeps_focus_key: "keeps-focus".into(),
            log_key: "town-log".into(),
            dialog: None,
        },
        options: (0..TOWNS)
            .map(|id| ExpectedOption {
                name: town_name(id),
                enabled: id % 10 != 3,
            })
            .collect(),
        allow_custom_value: config.allow_custom_value,
        auto_highlight: config.auto_highlight,
        filtering: vec![
            town_case("59", Some("16 results")),
            town_case("599", Some("1 result")),
            town_case("Town 59", Some("10 results")),
            town_case("wn 598", Some("1 result")),
            town_case("wn 597", None),
        ],
        no_match: "zz".into(),
        inline: config.inline.then(|| InlineCase {
            typed: "t".into(),
            shown: "town 000".into(),
            next: "o".into(),
            next_shown: "town 000".into(),
        }),
        virtual_rows: true,
        page_down_from_first: town_name(TOWNS_IN_VIEW as u32 - 1),
    };
    assert_eq!(
        pattern.filtering[0].listed.len(),
        16,
        "the expected rows are the test's own"
    );
    unsupported(check_pattern(&mut rt, Pattern::Combobox(Box::new(pattern))))
}

fn pinned(report: &PatternReport) {
    assert_eq!(missing(report), COMBOBOX_GAPS, "pinned");
    assert!(report.assertions > 300, "{} assertions", report.assertions);
}

#[test]
fn a_combobox_passes_the_combobox_pattern() {
    let report = check_fruit(STRICT, Place::Page);
    pinned(&report);
    let keys: Vec<Option<&str>> = report
        .unsupported
        .iter()
        .map(|u| u.node_key.as_deref())
        .collect();
    assert_eq!(
        keys,
        [
            Some("keeps-focus"),
            Some("fruit"),
            Some("fruit"),
            Some("fruit"),
            Some("fruit"),
            Some("fruit")
        ]
    );
    let expected: Vec<&str> = report
        .unsupported
        .iter()
        .map(|u| u.expected.as_str())
        .collect();
    assert_eq!(
        expected,
        [
            "the list closes",
            "the list opens",
            "list",
            "fruit-popup",
            "listbox",
            "combobox"
        ]
    );
}

#[test]
fn a_combobox_that_highlights_the_first_match_passes() {
    let config = Config {
        auto_highlight: true,
        ..STRICT
    };
    pinned(&check_fruit(config, Place::Page));
}

#[test]
fn a_combobox_that_keeps_typed_text_as_its_value_passes() {
    let config = Config {
        allow_custom_value: true,
        ..STRICT
    };
    pinned(&check_fruit(config, Place::Page));
}

#[test]
fn a_combobox_with_inline_completion_passes() {
    let config = Config {
        inline: true,
        ..STRICT
    };
    let report = check_fruit(config, Place::Page);
    pinned(&report);
    assert_eq!(
        report.unsupported[2].expected, "both",
        "aria-autocomplete with completion"
    );
}

#[test]
fn a_combobox_with_inline_completion_that_keeps_typed_text_passes() {
    let config = Config {
        inline: true,
        allow_custom_value: true,
        ..STRICT
    };
    pinned(&check_fruit(config, Place::Page));
}

#[test]
fn a_combobox_over_a_virtual_list_passes() {
    pinned(&check_towns(STRICT));
}

#[test]
fn a_combobox_over_a_virtual_list_with_completion_and_custom_text_passes() {
    let config = Config {
        inline: true,
        allow_custom_value: true,
        ..STRICT
    };
    pinned(&check_towns(config));
}

#[test]
fn a_combobox_in_a_dialog_passes() {
    pinned(&check_fruit(STRICT, Place::Dialog));
}

#[test]
fn the_checker_tells_a_combobox_from_what_its_fixture_claims() {
    type Lie = fn(&mut ComboboxPattern);
    let lies: [(&str, Lie); 7] = [
        ("an option that is not there", |p| {
            p.options.push(ExpectedOption {
                name: "Durian".into(),
                enabled: true,
            })
        }),
        ("a filter that lists another option", |p| {
            p.filtering[0].listed.push("Cherry".into())
        }),
        ("an announcement where there is silence", |p| {
            p.filtering[6].announcement = Some("1 result".into())
        }),
        ("silence where there is an announcement", |p| {
            p.filtering[1].announcement = None
        }),
        ("a highlight while typing", |p| p.auto_highlight = true),
        ("typed text kept as the value", |p| {
            p.allow_custom_value = true
        }),
        ("another page size", |p| {
            p.page_down_from_first = "Banana".into()
        }),
    ];
    for (name, lie) in lies {
        let mut rt = runtime(app(STRICT, Value::Empty));
        let mut pattern = fruit_pattern(STRICT, false);
        lie(&mut pattern);
        let result = check_pattern(&mut rt, Pattern::Combobox(Box::new(pattern)));
        assert!(
            matches!(result, Err(PatternError::Assertion { .. })),
            "{name}: {result:?}"
        );
    }
}
