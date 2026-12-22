use crate::common;

use common::combobox::*;
use common::drive::{drawn, named, settle};
use common::{FRUIT, grouped_options, grouped_with_headers_of_no_option};
use rune::{Key, KeyEvent, Mods};
use rune_ui_behaviors::ComboboxState;
use rune_ui_behaviors::testing::{
    ComboboxDialog, ComboboxFixture, ComboboxPattern, ExpectedOption, FilterCase, FreeTextCase,
    InlineCase, MultipleCombobox, Pattern, PatternError, PatternReport, check_pattern,
};
use ui_behaviors::combobox::{Combobox as Machine, Config, Filter, Value};

const STRICT: Config = Config {
    allow_custom_value: false,
    inline: false,
    auto_highlight: false,
    filter: Filter::Contains,
};

fn passes(result: Result<PatternReport, PatternError>) -> PatternReport {
    match result {
        Ok(report) => report,
        other => panic!("expected a full pass, got {other:?}"),
    }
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
                group: None,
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
        multiple: None,
        free_text: None,
    }
}

fn check_fruit(config: Config, place: Place) -> PatternReport {
    let mut app = app(config, Value::Empty);
    app.place = place;
    let mut rt = runtime(app);
    let pattern = fruit_pattern(config, place == Place::Dialog);
    passes(check_pattern(&mut rt, Pattern::Combobox(Box::new(pattern))))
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

fn town_pattern(config: Config) -> ComboboxPattern {
    ComboboxPattern {
        fixture: ComboboxFixture {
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
                group: None,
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
        multiple: None,
        free_text: None,
    }
}

fn check_towns(config: Config) -> PatternReport {
    let mut app = app(STRICT, Value::Empty);
    let town = Machine::new(&app.towns, Value::Empty, config).expect("no value");
    app.town = ComboboxState::new(town);
    app.town_rows = Rows::Virtual;
    let mut rt = runtime(app);
    let pattern = town_pattern(config);
    assert_eq!(
        pattern.filtering[0].listed.len(),
        16,
        "the expected rows are the test's own"
    );
    passes(check_pattern(&mut rt, Pattern::Combobox(Box::new(pattern))))
}

fn pinned(report: &PatternReport) {
    assert!(report.assertions > 300, "{} assertions", report.assertions);
}

#[test]
fn a_combobox_passes_the_combobox_pattern() {
    pinned(&check_fruit(STRICT, Place::Page));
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
    pinned(&check_fruit(config, Place::Page));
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
                group: None,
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

fn free_text_case(text: &str, listed: Vec<String>, submitted_key: &str) -> FreeTextCase {
    FreeTextCase {
        text: text.to_owned(),
        listed,
        submits_key: "submits".into(),
        submitted_key: submitted_key.into(),
    }
}

fn free_text_pattern(config: Config) -> ComboboxPattern {
    ComboboxPattern {
        free_text: Some(free_text_case(
            "berry ",
            vec!["Blueberry".into()],
            "submitted",
        )),
        ..fruit_pattern(config, false)
    }
}

fn check_free_text(app: App, pattern: ComboboxPattern) -> Result<PatternReport, PatternError> {
    let mut rt = runtime(app);
    check_pattern(&mut rt, Pattern::Combobox(Box::new(pattern)))
}

#[test]
fn a_free_text_combobox_passes() {
    let app = free_text_app("", STRICT);
    pinned(&passes(check_free_text(app, free_text_pattern(STRICT))));
}

#[test]
fn a_free_text_combobox_that_highlights_the_first_match_passes() {
    let config = Config {
        auto_highlight: true,
        ..STRICT
    };
    let app = free_text_app("", config);
    pinned(&passes(check_free_text(app, free_text_pattern(config))));
}

#[test]
fn a_free_text_combobox_whose_matcher_keeps_leading_spaces_passes() {
    // Text that starts with a space matches nothing, so " apple " highlights nothing even with
    // auto_highlight, and Enter submits it.
    let config = Config {
        auto_highlight: true,
        filter: Filter::Custom(|label, query| {
            let query = query.trim_end().to_lowercase();
            !query.starts_with(' ') && label.to_lowercase().contains(&query)
        }),
        ..STRICT
    };
    let app = free_text_app("", config);
    passes(check_free_text(app, free_text_pattern(config)));
}

#[test]
fn a_free_text_combobox_with_inline_completion_passes() {
    let config = Config {
        inline: true,
        ..STRICT
    };
    let app = free_text_app("", config);
    pinned(&passes(check_free_text(app, free_text_pattern(config))));
}

#[test]
fn a_free_text_combobox_over_a_virtual_list_passes() {
    let config = Config {
        inline: true,
        ..STRICT
    };
    let mut app = app(STRICT, Value::Empty);
    app.town = ComboboxState::new(Machine::free_text("", config));
    app.town_rows = Rows::Virtual;
    let pattern = ComboboxPattern {
        free_text: Some(free_text_case(
            "Town 59 ",
            towns_containing("Town 59"),
            "town-submitted",
        )),
        ..town_pattern(config)
    };
    pinned(&passes(check_free_text(app, pattern)));
}

#[test]
fn the_checker_tells_free_text_from_what_its_fixture_claims() {
    type Lie = fn(&mut App, &mut ComboboxPattern);
    let lies: [(&str, &str, Lie); 8] = [
        (
            "a combobox that puts its text back",
            "empty the field to list every option: the field's text",
            |app, _| {
                let machine = Machine::new(&app.fruits, Value::Empty, STRICT);
                app.fruit = ComboboxState::new(machine.expect("no value"));
            },
        ),
        (
            "a combobox that takes typed text only as the list closes",
            "empty the field to list every option: the field's text",
            |app, _| {
                let config = Config {
                    allow_custom_value: true,
                    ..STRICT
                };
                let machine = Machine::new(&app.fruits, Value::Empty, config);
                app.fruit = ComboboxState::new(machine.expect("no value"));
            },
        ),
        (
            "an app whose Enter submits nothing",
            "submits it as text: the submits",
            |app, _| app.submits_per_enter = 0,
        ),
        (
            "an app whose Enter submits twice",
            "submits it as text: the submits",
            |app, _| app.submits_per_enter = 2,
        ),
        (
            "an app that submits other text than the field's",
            "submits it as text: the values submitted",
            |app, _| app.submits_fixed_text = true,
        ),
        (
            "an app that hears each edit twice",
            "empty the field and close: every value heard since the last step, each once",
            |app, _| app.reports_each_change_twice = true,
        ),
        (
            "an app that submits a chosen option",
            "Enter commits the highlighted option: the submits",
            |app, _| app.submits_on_choice = true,
        ),
        (
            "words that list another option",
            "words typed into the emptied field: the option at place 1",
            |_, p| {
                if let Some(case) = &mut p.free_text {
                    case.listed = vec!["Banana".into()];
                }
            },
        ),
    ];
    for (name, caught_at, lie) in lies {
        let (mut app, mut pattern) = (free_text_app("", STRICT), free_text_pattern(STRICT));
        lie(&mut app, &mut pattern);
        match check_free_text(app, pattern) {
            Err(PatternError::Assertion { step, .. }) => {
                assert!(step.ends_with(caught_at), "{name}: caught at {step:?}")
            }
            other => panic!("{name}: expected an assertion to fail, got {other:?}"),
        }
    }
}

#[test]
fn a_free_text_pattern_the_check_cannot_hold_is_refused() {
    type Refused = fn(&mut ComboboxPattern);
    let refused: [(&str, Refused); 3] = [
        ("chips", |p| {
            p.multiple = multiple_pattern(&[], None).multiple
        }),
        ("words with no trailing space", |p| {
            if let Some(case) = &mut p.free_text {
                case.text = "berry".into();
            }
        }),
        ("spaces only", |p| {
            if let Some(case) = &mut p.free_text {
                case.text = "  ".into();
            }
        }),
    ];
    for (name, refuse) in refused {
        let mut pattern = free_text_pattern(STRICT);
        refuse(&mut pattern);
        match check_free_text(free_text_app("", STRICT), pattern) {
            Err(PatternError::Assertion { step, .. }) => {
                assert!(step.starts_with("fixture:"), "{name}: {step}")
            }
            other => panic!("{name}: expected a fixture failure, got {other:?}"),
        }
    }
}

#[test]
fn a_filter_lists_a_header_only_with_its_options_and_never_for_its_own_words() {
    let mut app = app(STRICT, Value::Empty);
    app.fruits = grouped_fruits();
    let machine = Machine::new(&app.fruits, Value::Empty, STRICT).expect("no value");
    app.fruit = ComboboxState::new(machine);
    let mut rt = runtime(app);
    let pattern = ComboboxPattern {
        options: grouped_options(),
        filtering: vec![
            case("b", &["Blueberry", "Banana"], Some("2 results")),
            case("an", &["Banana"], Some("1 result")),
            case(
                "e",
                &["Apple", "Quince", "Pear", "Blueberry"],
                Some("4 results"),
            ),
            case("ear", &["Pear"], Some("1 result")),
            case("berr", &["Blueberry"], None),
            case("pome", &[], Some("No results")),
        ],
        page_down_from_first: "Banana".into(),
        ..fruit_pattern(STRICT, false)
    };
    pinned(&passes(check_pattern(
        &mut rt,
        Pattern::Combobox(Box::new(pattern)),
    )));
}

fn grouped_towns_app(config: Config) -> App {
    let mut app = app(STRICT, Value::Empty);
    app.towns = grouped_towns();
    let town = Machine::new(&app.towns, Value::Empty, config).expect("no value");
    app.town = ComboboxState::new(town);
    app
}

fn grouped_town_pattern(config: Config) -> ComboboxPattern {
    let mut pattern = town_pattern(config);
    for option in &mut pattern.options {
        let id: u32 = option.name["Town ".len()..]
            .parse()
            .expect("a town's number");
        option.group = Some(block_name(id / 100));
    }
    pattern
}

#[test]
fn a_filter_over_virtual_rows_keeps_a_heading_while_its_group_lists_an_option() {
    let mut rt = runtime(grouped_towns_app(STRICT));
    let pattern = grouped_town_pattern(STRICT);
    pinned(&passes(check_pattern(
        &mut rt,
        Pattern::Combobox(Box::new(pattern)),
    )));
}

#[test]
fn a_fuzzy_filter_over_virtual_rows_that_highlights_its_only_match_passes() {
    let config = Config {
        auto_highlight: true,
        filter: Filter::Fuzzy,
        ..STRICT
    };
    let mut rt = runtime(grouped_towns_app(config));
    // "59" starting a word beats "59" inside one, which beats a 5 and a 9 apart, so Block 5
    // ranks first and the other blocks keep their order.
    let ranked = (590..600)
        .chain([559, 509, 519, 529, 539, 549, 569, 579, 589])
        .chain([59, 159, 259, 359, 459]);
    let pattern = ComboboxPattern {
        filtering: vec![
            FilterCase {
                text: "59".into(),
                listed: ranked.map(town_name).collect(),
                announcement: Some("24 results".into()),
            },
            town_case("599", Some("1 result")),
        ],
        ..grouped_town_pattern(config)
    };
    pinned(&passes(check_pattern(
        &mut rt,
        Pattern::Combobox(Box::new(pattern)),
    )));
}

#[test]
fn a_combobox_header_with_no_option_after_it_is_drawn_and_reads_nothing() {
    let mut app = app(STRICT, Value::Empty);
    app.fruits = grouped_with_headers_of_no_option();
    let machine = Machine::new(&app.fruits, Value::Empty, STRICT).expect("no value");
    app.fruit = ComboboxState::new(machine);
    let mut rt = runtime(app);
    rt.update(|_, tx| tx.focus("fruit", true));
    rt.frame(1.0 / 60.0);
    rt.key(KeyEvent {
        key: Key::Down,
        mods: Mods::default(),
    });
    settle(&mut rt);
    let tree = rt.accessibility_json();
    for group in ["Pome", "Berries"] {
        assert_eq!(named(&tree, group)[0]["role"], "group", "{group}");
    }
    for empty in ["Citrus", "Nuts"] {
        assert_eq!(
            named(&tree, empty),
            Vec::<&rune::rune_json::Value>::new(),
            "{empty}"
        );
        assert!(
            drawn(&rt, &format!("fruit/row/{empty}")),
            "{empty} is drawn"
        );
    }
}

#[test]
fn a_fuzzy_filter_ranks_options_within_their_groups_as_vercel_does() {
    let config = Config {
        filter: Filter::Fuzzy,
        ..STRICT
    };
    let mut app = app(config, Value::Empty);
    app.fruits = grouped_fruits();
    app.fruit = ComboboxState::new(Machine::new(&app.fruits, Value::Empty, config).unwrap());
    let mut rt = runtime(app);
    let pattern = ComboboxPattern {
        options: grouped_options(),
        filtering: vec![
            case("b", &["Banana", "Blueberry"], Some("2 results")),
            case("an", &["Banana"], Some("1 result")),
            case("ue", &["Blueberry", "Quince"], Some("2 results")),
            case(
                "e",
                &["Pear", "Apple", "Quince", "Blueberry"],
                Some("4 results"),
            ),
            case("pe", &["Pear", "Apple"], Some("2 results")),
            case("berr", &["Blueberry"], Some("1 result")),
            case("berry", &["Blueberry"], None),
            case("pome", &[], Some("No results")),
        ],
        page_down_from_first: "Banana".into(),
        ..fruit_pattern(config, false)
    };
    pinned(&passes(check_pattern(
        &mut rt,
        Pattern::Combobox(Box::new(pattern)),
    )));
}

fn multiple_pattern(values: &[&str], max: Option<usize>) -> ComboboxPattern {
    ComboboxPattern {
        multiple: Some(MultipleCombobox {
            values: values.iter().map(|value| (*value).to_owned()).collect(),
            max,
            chips_key: "fruit/chips".into(),
            remove_name: |name| format!("Remove {name}"),
            toward_chips: Key::Left,
        }),
        ..fruit_pattern(STRICT, false)
    }
}

fn check_multiple(values: &[&'static str], max: Option<usize>) -> PatternReport {
    let mut rt = runtime(multiple_app(values, max));
    let pattern = multiple_pattern(values, max);
    passes(check_pattern(&mut rt, Pattern::Combobox(Box::new(pattern))))
}

#[test]
fn a_multiple_combobox_and_its_chips_pass() {
    let report = check_multiple(&["Cherry", "Apricot"], None);
    assert!(report.assertions > 0);
}

#[test]
fn a_multiple_combobox_at_its_maximum_passes() {
    let report = check_multiple(&["Apple"], Some(3));
    assert!(report.assertions > 0);
}

#[test]
fn a_multiple_pattern_that_takes_typed_text_is_refused() {
    let mut rt = runtime(multiple_app(&[], None));
    let pattern = ComboboxPattern {
        allow_custom_value: true,
        ..multiple_pattern(&[], None)
    };
    match check_pattern(&mut rt, Pattern::Combobox(Box::new(pattern))) {
        Err(PatternError::Assertion { step, .. }) => {
            assert!(step.starts_with("fixture:"), "{step}")
        }
        other => panic!("expected a fixture failure, got {other:?}"),
    }
}
