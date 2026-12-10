//! The app's tabs checked against the WAI-ARIA tabs pattern, as an app's own test checks its
//! widgets, and the manifest the app needs held to the one rune-ui-behaviors is built with.

use std::collections::BTreeSet;

use rune_ui_behaviors::rune::{Key, KeyEvent, Mods};
use rune_ui_behaviors::testing::{
    ExpectedActivation, ExpectedEdge, ExpectedOrientation, ExpectedPanel, ExpectedTab, Pattern,
    TabsPattern, check_pattern,
};
use ui_behaviors_consumer::{SECTIONS, runtime};

#[test]
fn the_tabs_pass_the_wai_aria_tabs_pattern() {
    let pattern = TabsPattern {
        list_key: "sections".into(),
        name: "Settings".into(),
        before_key: "before".into(),
        after_key: "after".into(),
        tabs: SECTIONS
            .map(|name| ExpectedTab {
                name: name.into(),
                enabled: true,
                panel: ExpectedPanel::Static,
            })
            .into(),
        activation: ExpectedActivation::Automatic,
        orientation: ExpectedOrientation::Horizontal,
        rtl: false,
        edge: ExpectedEdge::Wrap,
        app_select: None,
        changes_key: "changes".into(),
        app_keys_key: "app-keys".into(),
        default_button_key: "default".into(),
    };
    let report = check_pattern(&mut runtime(), Pattern::Tabs(Box::new(pattern)))
        .unwrap_or_else(|error| panic!("{error:?}"));
    assert!(report.assertions > 50, "{} checks", report.assertions);
}

#[test]
fn tab_past_the_button_then_right_selects_the_second_section() {
    let mut rt = runtime();
    for key in [Key::Tab, Key::Tab, Key::Right] {
        rt.key(KeyEvent {
            key,
            mods: Mods::default(),
        });
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(rt.state.selected(), Some("Privacy"));
    assert_eq!(rt.state.changes, 1);
}

fn read(path: &str) -> String {
    let path = format!("{}/../../{path}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The crates every `[patch.crates-io]` table in a manifest, or in a README's TOML blocks, names.
fn patched(text: &str) -> BTreeSet<String> {
    let mut within = false;
    let mut names = BTreeSet::new();
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            within = line == "[patch.crates-io]";
        } else if within && line.contains("anomalyco/rune") {
            names.insert(
                line.split_whitespace()
                    .next()
                    .unwrap_or_default()
                    .to_owned(),
            );
        }
    }
    names
}

/// Every Rune rev a text names.
fn revs(text: &str) -> BTreeSet<String> {
    text.lines()
        .filter(|line| line.contains("anomalyco/rune"))
        .filter_map(|line| line.split("rev = \"").nth(1))
        .filter_map(|rest| rest.split('"').next())
        .map(str::to_owned)
        .collect()
}

#[test]
fn the_app_and_the_readme_pin_and_patch_rune_as_the_workspace_does() {
    let workspace = read("Cargo.toml");
    let app = read("examples/consumer/Cargo.toml");
    let readme = read("README.md");

    let rev = revs(&workspace);
    assert_eq!(rev.len(), 1, "one Rune rev in the workspace: {rev:?}");
    assert_eq!(revs(&app), rev, "the app's rev");
    assert_eq!(revs(&readme), rev, "the README's rev");

    let patches = patched(&workspace);
    assert_eq!(patches.len(), 3, "the workspace's patches: {patches:?}");
    assert_eq!(
        patched(&app),
        patches,
        "the app patches what the workspace patches"
    );
    let mut all = patches.clone();
    all.insert("naga".to_owned());
    all.insert("sctk-adwaita".to_owned());
    assert_eq!(
        patched(&readme),
        all,
        "the README shows Rune's whole table, naga and sctk-adwaita too"
    );
}
