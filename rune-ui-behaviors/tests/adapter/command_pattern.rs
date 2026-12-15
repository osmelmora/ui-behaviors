use crate::common;

use common::command::{App, EMPTY, FIELD_NAME, PALETTE_TITLE, app, runtime};
use rune_ui_behaviors::testing::{
    CommandPattern, ExpectedCommand, ExpectedPage, ExpectedPalette, FilterCase, Pattern,
    PatternError, check_pattern,
};
use ui_behaviors::command::Config;

fn command(name: &str, group: Option<&str>, value: &str) -> ExpectedCommand {
    ExpectedCommand {
        name: name.to_owned(),
        enabled: true,
        group: group.map(str::to_owned),
        ran: format!("action:{value}"),
        shortcut: None,
    }
}

fn with_shortcut(command: ExpectedCommand, spec: &str) -> ExpectedCommand {
    ExpectedCommand {
        shortcut: Some(spec.to_owned()),
        ..command
    }
}

fn case(text: &str, listed: &[&str], announcement: Option<&str>) -> FilterCase {
    FilterCase {
        text: text.to_owned(),
        listed: listed.iter().map(|name| (*name).to_owned()).collect(),
        announcement: announcement.map(str::to_owned),
    }
}

fn pattern() -> CommandPattern {
    let suggestions = Some("Suggestions");
    let settings = Some("Settings");
    CommandPattern {
        field_key: "inline".into(),
        list_key: "inline-popup".into(),
        name: FIELD_NAME.into(),
        before_key: "before".into(),
        last_action_key: "last-action".into(),
        commands: vec![
            command("Calendar", suggestions, "calendar"),
            with_shortcut(command("Search Emoji", suggestions, "emoji"), "mod+enter"),
            ExpectedCommand {
                enabled: false,
                ..with_shortcut(command("Calculator", suggestions, "calculator"), "mod+g")
            },
            with_shortcut(command("Profile", settings, "profile"), "mod+p"),
            with_shortcut(command("Billing", settings, "billing"), "mod+b"),
            command("Change theme…", settings, "theme"),
            with_shortcut(command("Settings", settings, "settings"), "mod+s"),
        ],
        page: ExpectedPage {
            typed: case("them", &["Change theme…"], Some("1 result")),
            commands: vec![
                command("Light", None, "light"),
                command("Dark", None, "dark"),
                command("System", None, "system"),
            ],
        },
        searches: vec![
            case("bil", &["Billing"], Some("1 result")),
            case("smiley", &["Search Emoji"], Some("1 result")),
            case("se", &["Settings", "Search Emoji"], Some("2 results")),
            case("calc", &["Calculator"], Some("1 result")),
            case("zzzz", &[], None),
        ],
        empty_message: Some(EMPTY.into()),
        palette: Some(ExpectedPalette {
            trigger_key: "palette".into(),
            shortcut: Some("mod+k".into()),
            title: PALETTE_TITLE.into(),
            field_key: "in-palette".into(),
            list_key: "in-palette-popup".into(),
        }),
        shortcuts_run: true,
    }
}

/// The app whose Search Emoji runs on ⌘Enter, or Ctrl+Enter off Apple platforms.
fn fixture() -> App {
    let mut app = app(Config::default());
    let emoji = app.rows.iter_mut().find(|row| row.key == "emoji");
    emoji.expect("the command").shortcut = Some("mod+enter");
    app
}

#[test]
fn a_command_list_and_its_palette_meet_vercels_specs_and_the_apg() {
    let mut rt = runtime(fixture());
    let report = check_pattern(&mut rt, Pattern::Command(Box::new(pattern())));
    let report = report.unwrap_or_else(|error| panic!("{error:#?}"));
    assert!(report.assertions > 1000, "{} assertions", report.assertions);
}

#[test]
fn a_command_row_that_draws_a_hidden_groups_label_draws_no_heading() {
    let mut app = fixture();
    app.subtitle = Some(("emoji", "Settings"));
    let mut rt = runtime(app);
    let report = check_pattern(&mut rt, Pattern::Command(Box::new(pattern())));
    report.unwrap_or_else(|error| panic!("{error:#?}"));
}

#[test]
fn a_page_that_keeps_a_modified_enter_from_the_field_fails() {
    let mut app = fixture();
    app.keeps_modified_enter = true;
    let mut rt = runtime(app);
    let error = check_pattern(&mut rt, Pattern::Command(Box::new(pattern()))).unwrap_err();
    let failed = "mod+enter runs Search Emoji while the text hides it";
    assert!(
        matches!(&error, PatternError::Assertion { step, .. } if step.starts_with(failed)),
        "{error:?}"
    );
}
